//! The words of an uploaded PDF (S7-X2) against a real PostgreSQL (`FERRUM_CONTRACTS_WORDS_TEST_DATABASE_URL`, emptied by each test; the tests
//! run one after another): an attached PDF asks Drive for its text once, Drive's answer for the file the contract holds becomes its search
//! text, an answer for a file it no longer holds is ignored, and a workspace without Drive saves as it did. Drive's answers are made here by
//! hand, exactly as Drive's engine leaves them (the request Done, its derivative's facts, its words in `drive_derived_text`); Drive's own
//! helper is not run. Written against Drive's branch gapclose/drive-1 (design S7 2.4, 2.12); not built yet.

use ferrum_kernel::tenant::NewTenant;
use ferrum_kernel::{Ctx, Db, DbConfig, Doc, Error, HookRegistry, Kernel, KernelSettings};
use ferrum_meta::Catalog;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

fn url(var: &str, default: &str) -> String {
    std::env::var(var).unwrap_or_else(|_| format!("postgres://ferrum:ferrum@localhost:5432/{default}"))
}

fn obj(v: Value) -> Doc {
    v.as_object().cloned().unwrap()
}

fn uid(v: &Value) -> Uuid {
    v.as_str().unwrap_or_else(|| panic!("not an id: {v}")).parse().unwrap()
}

/// An in-memory object store standing in for S3.
#[derive(Default)]
struct MemFiles(std::sync::Mutex<HashMap<String, Vec<u8>>>);

#[async_trait::async_trait]
impl ferrum_kernel::files::FileStore for MemFiles {
    async fn put(&self, key: &str, data: &[u8]) -> ferrum_kernel::Result<()> {
        self.0.lock().unwrap().insert(key.to_string(), data.to_vec());
        Ok(())
    }
    async fn get(&self, key: &str) -> ferrum_kernel::Result<Vec<u8>> {
        self.0.lock().unwrap().get(key).cloned().ok_or_else(|| Error::NotFound("object".into()))
    }
    async fn delete(&self, key: &str) -> ferrum_kernel::Result<()> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

fn opener(url: &str) -> ferrum_kernel::vault::Opener {
    ferrum_kernel::vault::Opener {
        database_url: url.to_string(),
        file: "/nonexistent/root.key".into(),
        kdf: ferrum_kernel::vault::Kdf { m_kib: 64, t: 1, p: 1 },
        ..Default::default()
    }
}

/// A PDF of one letter-size page.
fn pdf(label: &str) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    out.extend_from_slice(label.as_bytes());
    out
}

/// The tests share one database: each takes this first and runs alone.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn run<F: std::future::Future<Output = ()> + Send + 'static>(test: F) {
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().thread_stack_size(16 << 20).build().unwrap();
    rt.block_on(async { tokio::spawn(test).await.unwrap() });
}

/// A workspace of Northwind Legal: with Drive and the connector `contracts_drive`, or with Contracts alone.
struct W {
    k: Arc<Kernel>,
    tenant: Uuid,
    admin: Ctx,
    cm: Ctx,
}

async fn boot(with_drive: bool) -> W {
    let db_url = url("FERRUM_CONTRACTS_WORDS_TEST_DATABASE_URL", "ferrum_contracts_words_test");
    let db = Db::connect(DbConfig { url: db_url.clone(), max_connections: 16, ..Default::default() }).await.expect("connect");
    sqlx::raw_sql("drop schema if exists vault cascade; drop schema if exists public cascade; create schema public;").execute(&db.pool).await.expect("reset");
    ferrum_kernel::vault::open(&db, opener(&db_url), false).await.expect("the vault");
    let mut packages = ferrum_domain::packages().expect("platform packages");
    if with_drive {
        packages.extend(ferrum_app_drive::packages().expect("Drive's packages"));
    }
    let have: Vec<String> = packages.iter().map(|p| p.name().to_string()).collect();
    packages.extend(
        ferrum_app_contracts::packages().expect("app packages").into_iter().filter(|p| p.manifest.depends.iter().all(|d| have.contains(d) || d == "contracts")),
    );
    let installed: Vec<String> = if with_drive { vec!["contracts".into(), "contracts_drive".into()] } else { vec!["contracts".into()] };
    let catalog = Catalog::from_packages(packages).expect("catalog");
    let mut hooks = HookRegistry::default();
    ferrum_domain::register(&mut hooks);
    if with_drive {
        let drive_packages: Vec<String> = ferrum_app_drive::packages().unwrap().iter().map(|p| p.name().to_string()).collect();
        hooks.app("drive", &drive_packages, ferrum_app_drive::register);
        hooks.own("drive", &drive_packages);
    }
    let names: Vec<String> = ferrum_app_contracts::packages().unwrap().iter().map(|p| p.name().to_string()).collect();
    hooks.app("contracts", &names, ferrum_app_contracts::register);
    hooks.own("contracts", &names);
    let k = Kernel::boot(db, catalog, hooks, KernelSettings::default(), None).await.expect("boot");
    k.set_file_store(Arc::new(MemFiles::default()));
    ferrum_domain::maintenance(&k).await.expect("partitions");
    let tenant = k
        .create_tenant(NewTenant {
            slug: "legal".into(),
            name: "Northwind Legal".into(),
            admin_email: "admin@northwind.test".into(),
            admin_password: "Correct-Horse-9".into(),
            admin_name: None,
            packages: installed,
            settings: Some(json!({"timezone": "UTC"})),
        })
        .await
        .expect("tenant");
    let session = k.login("legal", "admin@northwind.test", "Correct-Horse-9").await.expect("login");
    let admin = k.load_ctx(tenant, session.user, Some(session.token_version), "it".into()).await.expect("ctx");
    let id = k.create_user(&admin, "cm@northwind.test", "cm@northwind.test", Some("Correct-Horse-9"), &["Contract Manager".to_string()], false).await.unwrap();
    let s = k.login("legal", "cm@northwind.test", "Correct-Horse-9").await.unwrap();
    let cm = k.load_ctx(tenant, id, Some(s.token_version), "it".into()).await.unwrap();
    k.insert(&cm, "ContractSettings", obj(json!({"approval_threshold": "10000", "signatory_name": "Nora Chief", "signatory_email": "nora@northwind.test"})))
        .await
        .expect("settings");
    W { k, tenant, admin, cm }
}

impl W {
    async fn upload(&self, label: &str) -> Value {
        self.k.store_file(&self.cm, None, &format!("{label}.pdf"), "application/pdf", &pdf(label)).await.unwrap()
    }

    /// A draft contract with `file` attached as its PDF.
    async fn contract(&self, title: &str, file: &Value) -> Uuid {
        let made = self
            .k
            .insert(
                &self.cm,
                "Contract",
                obj(json!({"title": title, "counterparty_name": "Globex", "counterparty_email": "legal@globex.test", "document": file["url"],
                           "starts_on": "2026-01-01", "ends_on": "2027-12-31"})),
            )
            .await
            .expect("contract");
        uid(&made["id"])
    }

    async fn act(&self, contract: Uuid, action: &str, params: Value) {
        self.k.run_action(&self.cm, "Contract", contract, action, params).await.unwrap_or_else(|e| panic!("{action}: {e:?}"));
    }

    async fn body(&self, contract: Uuid) -> Option<String> {
        self.k.get(&self.admin, "Contract", contract, false).await.unwrap()["body_text"].as_str().filter(|t| !t.is_empty()).map(str::to_string)
    }

    /// How many requests of `kind` Drive holds for `contract` (none where the table does not exist).
    async fn requests(&self, contract: Uuid, kind: &str) -> i64 {
        let mut tx = self.k.db.tenant_tx(self.tenant).await.unwrap();
        let table: Option<String> = sqlx::query_scalar("select to_regclass('e_drive_derivative_request')::text").fetch_one(&mut *tx).await.unwrap();
        let n = if table.is_some() {
            sqlx::query_scalar("select count(*) from e_drive_derivative_request where tenant_id = $1 and for_record = $2 and kind = $3")
                .bind(self.tenant)
                .bind(contract.to_string())
                .bind(kind)
                .fetch_one(&mut *tx)
                .await
                .unwrap()
        } else {
            0
        };
        tx.commit().await.unwrap();
        n
    }

    /// The newest request of `kind` for `contract`, made Done by hand as Drive's engine leaves it: its derivative's facts, and its
    /// words when it has any. The request's id and the file it was asked of.
    async fn made(&self, contract: Uuid, kind: &str, words: Option<&str>, facts: Value) -> (Uuid, Uuid) {
        let mut tx = self.k.db.tenant_tx(self.tenant).await.unwrap();
        let (request, derivative, source): (Uuid, Option<String>, String) = sqlx::query_as(
            "select id, derivative, source from e_drive_derivative_request where tenant_id = $1 and for_record = $2 and kind = $3 order by created_at desc limit 1",
        )
        .bind(self.tenant)
        .bind(contract.to_string())
        .bind(kind)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        let derivative = derivative.expect("the request names its derivative");
        sqlx::query("update e_drive_derivative_request set state = 'Done' where tenant_id = $1 and id = $2")
            .bind(self.tenant)
            .bind(request)
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("update drive_derivative set state = 'done', facts = $3::jsonb, done_at = now() where tenant_id = $1 and id = $2::uuid")
            .bind(self.tenant)
            .bind(&derivative)
            .bind(facts.to_string())
            .execute(&mut *tx)
            .await
            .unwrap();
        if let Some(words) = words {
            sqlx::query(
                "insert into drive_derived_text (tenant_id, derivative, words) values ($1, $2::uuid, $3) on conflict (tenant_id, derivative) do update set words = excluded.words",
            )
            .bind(self.tenant)
            .bind(&derivative)
            .bind(words)
            .execute(&mut *tx)
            .await
            .unwrap();
        }
        tx.commit().await.unwrap();
        (request, source.parse().unwrap())
    }

    /// What Drive says when a request ends (its event), told as Drive tells it, and delivered.
    async fn told(&self, contract: Uuid, request: Uuid, kind: &str, source: Uuid) {
        let mut tx = self.k.db.tenant_tx(self.tenant).await.unwrap();
        let payload = json!({"request": request.to_string(), "kind": kind, "state": "Done", "source": source.to_string(), "for_entity": "Contract", "for_record": contract.to_string()});
        ferrum_kernel::outbox::enqueue(&mut tx, self.tenant, "drive.derivative_ready", Some("DriveDerivativeRequest"), Some(request), payload).await.unwrap();
        tx.commit().await.unwrap();
        while self.k.dispatch_outbox_once().await.unwrap() > 0 {}
    }

    async fn found(&self, words: &str) -> usize {
        self.k.list(&self.admin, "Contract", &ferrum_kernel::query::ListQuery { search: Some(words.into()), ..Default::default() }).await.unwrap().rows.len()
    }
}

fn file_id(file: &Value) -> Uuid {
    uid(&json!(file["url"].as_str().unwrap().rsplit('/').next().unwrap()))
}

const WORDS: &str = "The supplier delivers within thirty days of the order";

#[test]
fn an_attached_pdf_becomes_searchable() {
    run(async {
        let w = boot(true).await;
        let first = w.upload("first").await;
        let contract = w.contract("Uploaded terms", &first).await;
        assert_eq!(w.requests(contract, "text").await, 0, "nothing is asked of Drive until the contract is submitted");

        // Submitting freezes the PDF as a version and asks Drive for its words, once.
        w.act(contract, "submit_contract", Value::Null).await;
        assert_eq!(w.requests(contract, "text").await, 1, "one request for the text of the PDF, tied to the contract");
        w.act(contract, "withdraw_approval", json!({"reason": "Again"})).await;
        w.act(contract, "submit_contract", Value::Null).await;
        assert_eq!(w.requests(contract, "text").await, 1, "the same PDF is not asked for twice (the gate key names the contract and the file)");

        // Drive's answer for the file the contract holds is its search text.
        assert_eq!(w.body(contract).await, None);
        let (request, source) = w.made(contract, "text", Some(WORDS), json!({"pages": 1, "chars": 53})).await;
        assert_eq!(source, file_id(&first));
        w.told(contract, request, "text", source).await;
        assert_eq!(w.body(contract).await.as_deref(), Some(WORDS), "found by what its PDF says");
        assert_eq!(w.found("thirty days").await, 1, "a search for the words finds the contract");
        // Told again: nothing changes.
        w.told(contract, request, "text", source).await;
        assert_eq!(w.body(contract).await.as_deref(), Some(WORDS));

        // A typed contract keeps its own body's words: Drive's answer for its document does not replace them.
        let typed = uid(&w
            .k
            .insert(
                &w.cm,
                "Contract",
                obj(json!({"title": "Typed terms", "contract_type": "Service", "counterparty_name": "Globex", "counterparty_email": "legal@globex.test",
                           "starts_on": "2026-01-01", "ends_on": "2027-12-31"})),
            )
            .await
            .expect("typed contract")["id"]);
        w.act(typed, "submit_contract", Value::Null).await;
        let body = w.body(typed).await.expect("a typed body has words of its own");
        let held = w.k.get(&w.admin, "Contract", typed, false).await.unwrap();
        let document = uid(&json!(held["document"].as_str().expect("its body is a document").rsplit('/').next().unwrap()));
        // Drive's answer for that document (a request made by hand for another contract stands in for it): the contract's own
        // words stay, whatever the answer says.
        let (other, _) = w.made(contract, "text", Some("Other words from Drive"), json!({})).await;
        w.told(typed, other, "text", document).await;
        assert_eq!(w.body(typed).await, Some(body), "a typed contract's words stay its body's");
    });
}

#[test]
fn a_replaced_document_ignores_the_old_result() {
    run(async {
        let w = boot(true).await;
        let first = w.upload("first").await;
        let contract = w.contract("Replaced terms", &first).await;
        w.act(contract, "submit_contract", Value::Null).await;
        let (old_request, old_source) = w.made(contract, "text", Some("Words of the first file"), json!({})).await;

        // An answer for a file the contract never held is ignored.
        w.told(contract, old_request, "text", Uuid::now_v7()).await;
        assert_eq!(w.body(contract).await, None, "words of a file it never held");

        // The document is replaced before the first result is told: the first file's words are nobody's now.
        let second = w.upload("second").await;
        w.act(contract, "withdraw_approval", json!({"reason": "Another PDF"})).await;
        w.k.update(&w.cm, "Contract", contract, obj(json!({"document": second["url"]})), None).await.expect("a draft's PDF changes");
        w.act(contract, "submit_contract", Value::Null).await;
        assert_eq!(w.requests(contract, "text").await, 2, "the new file is asked for on its own");
        w.told(contract, old_request, "text", old_source).await;
        assert_eq!(w.body(contract).await, None, "the old result is ignored");

        // The new file's answer is kept.
        let (request, source) = w.made(contract, "text", Some("Words of the second file"), json!({})).await;
        assert_eq!(source, file_id(&second));
        w.told(contract, request, "text", source).await;
        assert_eq!(w.body(contract).await.as_deref(), Some("Words of the second file"));
    });
}

#[test]
fn without_drive_derivatives_the_contract_saves() {
    run(async {
        let w = boot(false).await;
        let first = w.upload("first").await;
        let contract = w.contract("No Drive here", &first).await;
        // The upload and the submit succeed: nothing is asked of an app that is not installed.
        w.act(contract, "submit_contract", Value::Null).await;
        assert_eq!(w.requests(contract, "text").await, 0, "no request, and no table to hold one");
        assert_eq!(w.body(contract).await, None);
        let held = w.k.get(&w.admin, "Contract", contract, false).await.unwrap();
        assert_eq!(held["status"], "Approved", "approved as it always was");
    });
}

#[test]
fn a_scanned_pdf_is_asked_for_recognition_once() {
    run(async {
        let w = boot(true).await;
        let scan = w.upload("scan").await;
        let contract = w.contract("Scanned terms", &scan).await;
        w.act(contract, "submit_contract", Value::Null).await;
        assert_eq!(w.requests(contract, "ocr").await, 0, "recognition is asked only of a scan");

        // Drive read the page and found no words, and says it is a scan: the same file is asked for as `ocr`, once, however
        // often the event comes.
        let (request, source) = w.made(contract, "text", None, json!({"pages": 1, "chars": 0, "scanned": true})).await;
        w.told(contract, request, "text", source).await;
        w.told(contract, request, "text", source).await;
        assert_eq!(w.requests(contract, "ocr").await, 1, "one request for recognition (the gate key names the contract and the file)");
        assert_eq!(w.body(contract).await, None, "no words yet");

        // Drive's recognition is kept as a text result is.
        let (ocr, ocr_source) = w.made(contract, "ocr", Some("invoice ninety"), json!({"pages": 1, "chars": 14, "scanned": true})).await;
        assert_eq!(ocr_source, source, "the same file");
        w.told(contract, ocr, "ocr", source).await;
        assert_eq!(w.body(contract).await.as_deref(), Some("invoice ninety"));
        assert_eq!(w.found("ninety").await, 1, "found by what the scan says");
        assert_eq!(w.requests(contract, "ocr").await, 1, "and nothing more is asked");
    });
}

#[test]
fn a_pdf_with_no_words_that_is_not_scanned_asks_nothing() {
    run(async {
        let w = boot(true).await;
        let blank = w.upload("blank").await;
        let contract = w.contract("Blank terms", &blank).await;
        w.act(contract, "submit_contract", Value::Null).await;
        let (request, source) = w.made(contract, "text", None, json!({"pages": 1, "chars": 0, "scanned": false})).await;
        w.told(contract, request, "text", source).await;
        assert_eq!(w.requests(contract, "ocr").await, 0, "a PDF that is not a scan is not read again");
        assert_eq!(w.body(contract).await, None);
    });
}
