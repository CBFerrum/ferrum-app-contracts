//! The words of an uploaded PDF (S7-X2) against a real PostgreSQL (`FERRUM_CONTRACTS_WORDS_TEST_DATABASE_URL`), with Drive installed: an
//! attached PDF asks Drive for its text once, Drive's answer for the file the contract holds becomes its search text, and an answer
//! for a file it no longer holds is ignored. Written against the Drive branch's derivative engine (design S7 2.4, 2.12); not built yet.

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

#[test]
fn an_uploaded_pdfs_words_come_from_drive() {
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().thread_stack_size(16 << 20).build().unwrap();
    rt.block_on(async { tokio::spawn(scenario()).await.unwrap() });
}

async fn scenario() {
    let db_url = url("FERRUM_CONTRACTS_WORDS_TEST_DATABASE_URL", "ferrum_contracts_words_test");
    let db = Db::connect(DbConfig { url: db_url.clone(), max_connections: 16, ..Default::default() }).await.expect("connect");
    sqlx::raw_sql("drop schema if exists vault cascade; drop schema if exists public cascade; create schema public;").execute(&db.pool).await.expect("reset");
    ferrum_kernel::vault::open(&db, opener(&db_url), false).await.expect("the vault");
    let mut packages = ferrum_domain::packages().expect("platform packages");
    packages.extend(ferrum_app_drive::packages().expect("Drive's packages"));
    let have: Vec<String> = packages.iter().map(|p| p.name().to_string()).collect();
    packages.extend(
        ferrum_app_contracts::packages().expect("app packages").into_iter().filter(|p| p.manifest.depends.iter().all(|d| have.contains(d) || d == "contracts")),
    );
    let catalog = Catalog::from_packages(packages).expect("catalog");
    let mut hooks = HookRegistry::default();
    ferrum_domain::register(&mut hooks);
    let drive_packages: Vec<String> = ferrum_app_drive::packages().unwrap().iter().map(|p| p.name().to_string()).collect();
    hooks.app("drive", &drive_packages, ferrum_app_drive::register);
    hooks.own("drive", &drive_packages);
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
            packages: vec!["contracts".into(), "contracts_drive".into()],
            settings: Some(json!({"timezone": "UTC"})),
        })
        .await
        .expect("tenant");
    let session = k.login("legal", "admin@northwind.test", "Correct-Horse-9").await.expect("login");
    let admin = k.load_ctx(tenant, session.user, Some(session.token_version), "it".into()).await.expect("ctx");
    let cm = {
        let id =
            k.create_user(&admin, "cm@northwind.test", "cm@northwind.test", Some("Correct-Horse-9"), &["Contract Manager".to_string()], false).await.unwrap();
        let s = k.login("legal", "cm@northwind.test", "Correct-Horse-9").await.unwrap();
        k.load_ctx(tenant, id, Some(s.token_version), "it".into()).await.unwrap()
    };
    let requests = |contract: Uuid| {
        let k = k.clone();
        async move {
            let mut tx = k.db.tenant_tx(tenant).await.unwrap();
            let n: i64 = sqlx::query_scalar("select count(*) from e_drive_derivative_request where tenant_id = $1 and for_record = $2 and kind = 'text'")
                .bind(tenant)
                .bind(contract.to_string())
                .fetch_one(&mut *tx)
                .await
                .unwrap();
            tx.commit().await.unwrap();
            n
        }
    };
    let first = k.store_file(&cm, None, "terms.pdf", "application/pdf", &pdf("first")).await.unwrap();
    let made = k
        .insert(
            &cm,
            "Contract",
            obj(json!({"title": "Uploaded terms", "counterparty_name": "Globex", "counterparty_email": "legal@globex.test", "document": first["url"],
                       "starts_on": "2026-01-01", "ends_on": "2027-12-31"})),
        )
        .await
        .expect("contract");
    let contract = uid(&made["id"]);
    assert_eq!(requests(contract).await, 0, "nothing is asked of Drive until the contract is submitted");

    // Submitting freezes the PDF as a version and asks Drive for its words, once.
    k.run_action(&cm, "Contract", contract, "submit_contract", Value::Null).await.expect("submitted");
    assert_eq!(requests(contract).await, 1, "one request for the text of the PDF, tied to the contract");
    k.run_action(&cm, "Contract", contract, "withdraw_approval", json!({"reason": "Again"})).await.unwrap();
    k.run_action(&cm, "Contract", contract, "submit_contract", Value::Null).await.expect("submitted again");
    assert_eq!(requests(contract).await, 1, "the same PDF is not asked for twice");

    // Drive's answer for the file the contract holds becomes its search text. The answer is made here as Drive's engine
    // leaves it (the request Done, its words kept), and told as Drive tells it.
    let source = uid(&json!(first["url"].as_str().unwrap().rsplit('/').next().unwrap()));
    let mut tx = k.db.tenant_tx(tenant).await.unwrap();
    let (request, derivative): (Uuid, Option<String>) =
        sqlx::query_as("select id, derivative from e_drive_derivative_request where tenant_id = $1 and for_record = $2")
            .bind(tenant)
            .bind(contract.to_string())
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    sqlx::query("update e_drive_derivative_request set state = 'Done' where tenant_id = $1 and id = $2")
        .bind(tenant)
        .bind(request)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "insert into drive_derived_text (tenant_id, derivative, words) select $1, $2::uuid, 'The supplier delivers within thirty days of the order' \
         on conflict (tenant_id, derivative) do update set words = excluded.words",
    )
    .bind(tenant)
    .bind(derivative.expect("the request names its derivative"))
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    let told = |request: Uuid, source: Uuid| {
        let k = k.clone();
        async move {
            let mut tx = k.db.tenant_tx(tenant).await.unwrap();
            let payload = json!({"request": request.to_string(), "kind": "text", "state": "Done", "source": source.to_string(), "for_entity": "Contract", "for_record": contract.to_string()});
            ferrum_kernel::outbox::enqueue(&mut tx, tenant, "drive.derivative_ready", Some("DriveDerivativeRequest"), Some(request), payload).await.unwrap();
            tx.commit().await.unwrap();
            while k.dispatch_outbox_once().await.unwrap() > 0 {}
        }
    };
    // An answer for a file the contract does not hold is ignored (a document replaced meanwhile).
    told(request, Uuid::now_v7()).await;
    let held = k.get(&admin, "Contract", contract, false).await.unwrap();
    assert!(held["body_text"].as_str().is_none_or(str::is_empty), "words of a file it never held: {held:?}");
    told(request, source).await;
    let held = k.get(&admin, "Contract", contract, false).await.unwrap();
    assert_eq!(held["body_text"], "The supplier delivers within thirty days of the order", "found by what its PDF says");
    let found = k.list(&admin, "Contract", &ferrum_kernel::query::ListQuery { search: Some("thirty days".into()), ..Default::default() }).await.unwrap();
    assert_eq!(found.rows.len(), 1, "a search for the words finds the contract");

    // The system's own context is not needed anywhere above: the contract saved and moved without Drive's help in every step.
    let _ = Ctx::system(tenant, k.registry.schema(tenant).await.unwrap());
}
