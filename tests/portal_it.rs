//! The Counterparty portal role (S4-CT1) against a real PostgreSQL (`FERRUM_CONTRACTS_PORTAL_TEST_DATABASE_URL`, default
//! `postgres://ferrum:ferrum@localhost:5432/ferrum_contracts_portal_test`; reset first): the people on the other side of a
//! contract read the contracts that name their address as the counterparty or among the signatories, once those are out for
//! signature, and nothing else of the workspace: not a draft, not another's contract, not a confidential one of someone else's,
//! not what staff keep, and they change nothing.

use ferrum_kernel::query::{Filter, ListQuery};
use ferrum_kernel::tenant::NewTenant;
use ferrum_kernel::{Ctx, Db, DbConfig, Doc, Error, HookRegistry, Kernel, KernelSettings};
use ferrum_meta::Catalog;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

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

fn refused<V: std::fmt::Debug>(r: Result<V, Error>, kind: &str) {
    let ok = matches!((&r, kind), (Err(Error::Forbidden(_)), "forbidden") | (Err(Error::NotFound(_)), "not found"));
    assert!(ok, "expected {kind}, got {r:?}");
}

struct W {
    k: Arc<Kernel>,
    tenant: Uuid,
    admin: Ctx,
}

impl W {
    /// A portal person with `email`, as one who signed in by a mailed code (a customer's session).
    async fn portal(&self, email: &str) -> Ctx {
        let id = self.k.create_user(&self.admin, email, email, None, &[], false).await.expect("user");
        self.k.set_user_kind(&self.admin, id, "portal").await.expect("a portal person");
        let version = self.k.token_version(self.tenant, id).await.expect("token version");
        self.k.load_ctx(self.tenant, id, Some(version), "it".into()).await.expect("ctx")
    }

    /// A contract with `counterparty` and these `signers` (emails), moved to `status` as the system does when Sign reports.
    async fn contract(&self, title: &str, counterparty: &str, signers: &[&str], confidential: bool, status: &str) -> Uuid {
        let people: Vec<Value> = signers.iter().map(|e| json!({"name": e, "email": e, "role": "Witness", "signing_order": 1})).collect();
        let made = self
            .k
            .insert(
                &self.admin,
                "Contract",
                obj(
                    json!({"title": title, "counterparty_name": counterparty, "counterparty_email": counterparty, "value": "4000", "confidential": confidential,
                           "request_note": "Staff only", "department": "Finance", "starts_on": "2026-01-01", "ends_on": "2027-12-31", "signatories": people}),
                ),
            )
            .await
            .unwrap_or_else(|e| panic!("insert {title}: {e:?}"));
        let id = uid(&made["id"]);
        if status != "Draft" {
            let system = Ctx::system(self.tenant, self.k.registry.schema(self.tenant).await.unwrap());
            let mut tx = self.k.db.tenant_tx(self.tenant).await.unwrap();
            self.k.set_values_tx(&system, &mut tx, "Contract", id, obj(json!({"status": status}))).await.unwrap();
            tx.commit().await.unwrap();
        }
        id
    }

    async fn seen(&self, who: &Ctx) -> Vec<Uuid> {
        let mut ids: Vec<Uuid> = self.k.list(who, "Contract", &ListQuery::default()).await.unwrap().rows.iter().map(|r| uid(&r["id"])).collect();
        ids.sort();
        ids
    }
}

/// The test database a suite runs in: the variable, else the default name on the local server.
fn url(var: &str, default: &str) -> String {
    std::env::var(var).unwrap_or_else(|_| format!("postgres://ferrum:ferrum@localhost:5432/{default}"))
}

fn sorted(mut v: Vec<Uuid>) -> Vec<Uuid> {
    v.sort();
    v
}

#[test]
fn the_counterparty_portal_role() {
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().thread_stack_size(16 << 20).build().unwrap();
    rt.block_on(async { tokio::spawn(scenario()).await.unwrap() });
}

async fn scenario() {
    let url = url("FERRUM_CONTRACTS_PORTAL_TEST_DATABASE_URL", "ferrum_contracts_portal_test");
    let db = Db::connect(DbConfig { url: url.clone(), max_connections: 8, ..Default::default() }).await.expect("connect");
    sqlx::raw_sql("drop schema if exists vault cascade; drop schema if exists public cascade; create schema public;").execute(&db.pool).await.expect("reset");
    ferrum_kernel::vault::open(&db, opener(&url), false).await.expect("the vault");
    // Without Sign at all (S11-C1, contracts_install_without_sign): Contracts installs and runs on the platform alone; its
    // connector with Sign (contracts_sign) waits for Sign and is left out here.
    let mut packages = ferrum_domain::packages().expect("platform packages");
    let have: Vec<String> = packages.iter().map(|p| p.name().to_string()).collect();
    packages.extend(
        ferrum_app_contracts::packages().expect("app packages").into_iter().filter(|p| p.manifest.depends.iter().all(|d| have.contains(d) || d == "contracts")),
    );
    assert!(packages.iter().any(|p| p.name() == "contracts") && !packages.iter().any(|p| p.name() == "contracts_sign" || p.name() == "sign"));
    let catalog = Catalog::from_packages(packages).expect("catalog");
    let mut hooks = HookRegistry::default();
    ferrum_domain::register(&mut hooks);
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
            packages: vec!["contracts".into()],
            settings: Some(json!({"timezone": "UTC"})),
        })
        .await
        .expect("tenant");
    let session = k.login("legal", "admin@northwind.test", "Correct-Horse-9").await.expect("login");
    let admin = k.load_ctx(tenant, session.user, Some(session.token_version), "it".into()).await.expect("ctx");
    let w = W { k: k.clone(), tenant, admin };
    let ann = w.portal("ann@acme.test").await;
    let bea = w.portal("bea@beta.test").await;
    let nobody = w.portal("nobody@elsewhere.test").await;

    // ───────────── counterparty_sees_only_their_contracts ─────────────
    let ann_out = w.contract("Acme supply, out for signature", "ann@acme.test", &["ann@acme.test", "nora@northwind.test"], false, "Out for Signature").await;
    let ann_active = w.contract("Acme support", "ann@acme.test", &[], false, "Active").await;
    let ann_signed = w.contract("Acme licence", "ann@acme.test", &[], false, "Signed").await;
    let ann_expired = w.contract("Acme old lease", "ann@acme.test", &[], false, "Expired").await;
    let ann_ended = w.contract("Acme old supply", "ann@acme.test", &[], false, "Terminated").await;
    let bea_active = w.contract("Beta support", "bea@beta.test", &[], false, "Active").await;
    // Named among the signatories only: a witness on a contract with a third party.
    let witnessed = w.contract("Gamma and Delta", "ceo@gamma.test", &["ann@acme.test"], false, "Signed").await;
    assert_eq!(w.seen(&ann).await, sorted(vec![ann_out, ann_active, ann_signed, ann_expired, ann_ended, witnessed]));
    assert_eq!(w.seen(&bea).await, vec![bea_active]);
    assert!(w.seen(&nobody).await.is_empty(), "an address no contract names reads none");
    // A single record agrees with the list, for each way in and each way out.
    w.k.get(&ann, "Contract", ann_out, false).await.expect("her contract out for signature");
    w.k.get(&ann, "Contract", witnessed, false).await.expect("one she witnesses");
    refused(w.k.get(&ann, "Contract", bea_active, false).await, "not found");
    refused(w.k.get(&bea, "Contract", ann_out, false).await, "not found");
    refused(w.k.get(&nobody, "Contract", ann_out, false).await, "not found");
    // A search or a filter cannot reach past the rule.
    let by_title = w.k.list(&bea, "Contract", &ListQuery { search: Some("Acme".into()), ..Default::default() }).await.unwrap();
    assert!(by_title.rows.is_empty(), "a search does not find another's contract");
    let by_filter =
        w.k.list(&bea, "Contract", &ListQuery { filters: vec![Filter::eq("counterparty_email", "ann@acme.test")], ..Default::default() }).await.unwrap();
    assert!(by_filter.rows.is_empty(), "a filter on another's address finds nothing");
    // Their own record: what the contract says, not what staff keep.
    let seen = w.k.get(&ann, "Contract", ann_out, false).await.unwrap();
    assert_eq!((seen["title"].as_str(), seen["status"].as_str()), (Some("Acme supply, out for signature"), Some("Out for Signature")));
    assert_eq!(seen["signatories"].as_array().map(Vec::len), Some(2), "who signs is shown");
    for hidden in [
        "request_note",
        "owner",
        "department",
        "readers",
        "deviation_score",
        "decision_note",
        "versions",
        "clauses",
        "submitted_by",
        "sign_request",
        "confidential",
    ] {
        assert!(seen.get(hidden).is_none_or(Value::is_null) || seen[hidden] == json!([]), "{hidden} is staff's: {seen:?}");
    }
    let listed = w.k.list(&ann, "Contract", &ListQuery::default()).await.unwrap();
    assert!(listed.rows.iter().all(|r| r.get("request_note").is_none_or(Value::is_null) && r.get("owner").is_none_or(Value::is_null)));
    // They read their contract and change nothing: no edit, no new contract, no action.
    refused(w.k.update(&ann, "Contract", ann_out, obj(json!({"title": "Changed by the other side"})), None).await, "forbidden");
    refused(w.k.insert(&ann, "Contract", obj(json!({"title": "Mine", "counterparty_name": "Acme", "counterparty_email": "ann@acme.test"}))).await, "forbidden");
    refused(w.k.run_action(&ann, "Contract", ann_active, "terminate_contract", json!({"reason": "No", "terminated_on": "2026-12-01"})).await, "forbidden");
    refused(w.k.run_action(&ann, "Contract", ann_active, "renew_contract", Value::Null).await, "forbidden");
    // Staff's own list is untouched by the role.
    assert_eq!(w.k.list(&w.admin, "Contract", &ListQuery::default()).await.unwrap().rows.len(), 7);

    // ───────────── draft_not_shown ─────────────
    let draft = w.contract("Acme draft", "ann@acme.test", &["ann@acme.test"], false, "Draft").await;
    let review = w.contract("Acme in review", "ann@acme.test", &["ann@acme.test"], false, "In Review").await;
    let approved = w.contract("Acme approved, not sent", "ann@acme.test", &["ann@acme.test"], false, "Approved").await;
    let withdrawn = w.contract("Acme withdrawn request", "ann@acme.test", &["ann@acme.test"], false, "Withdrawn").await;
    for hidden in [draft, review, approved, withdrawn] {
        refused(w.k.get(&ann, "Contract", hidden, false).await, "not found");
    }
    assert_eq!(w.seen(&ann).await, sorted(vec![ann_out, ann_active, ann_signed, ann_expired, ann_ended, witnessed]), "none of the four is listed");
    // The day Sign has it, it is hers: the status is what opens it, and moving it back closes it again.
    let system = Ctx::system(tenant, k.registry.schema(tenant).await.unwrap());
    let mut tx = k.db.tenant_tx(tenant).await.unwrap();
    k.set_values_tx(&system, &mut tx, "Contract", approved, obj(json!({"status": "Out for Signature"}))).await.unwrap();
    tx.commit().await.unwrap();
    w.k.get(&ann, "Contract", approved, false).await.expect("out for signature, so hers to read");
    let mut tx = k.db.tenant_tx(tenant).await.unwrap();
    k.set_values_tx(&system, &mut tx, "Contract", approved, obj(json!({"status": "Approved"}))).await.unwrap();
    tx.commit().await.unwrap();
    refused(w.k.get(&ann, "Contract", approved, false).await, "not found");

    // ───────────── confidential_reached_only_as_party ─────────────
    let secret_ann = w.contract("Acme side letter", "ann@acme.test", &[], true, "Signed").await;
    let secret_bea = w.contract("Beta side letter", "bea@beta.test", &[], true, "Signed").await;
    let secret_witness = w.contract("Gamma side letter", "ceo@gamma.test", &["bea@beta.test"], true, "Signed").await;
    // A party reads their own confidential contract, and no other.
    w.k.get(&ann, "Contract", secret_ann, false).await.expect("a confidential contract names her as the party");
    w.k.get(&bea, "Contract", secret_witness, false).await.expect("one that names her among the signers");
    refused(w.k.get(&ann, "Contract", secret_bea, false).await, "not found");
    refused(w.k.get(&ann, "Contract", secret_witness, false).await, "not found");
    refused(w.k.get(&nobody, "Contract", secret_ann, false).await, "not found");
    assert!(w.seen(&ann).await.contains(&secret_ann) && !w.seen(&ann).await.contains(&secret_bea));
    assert_eq!(w.seen(&bea).await, sorted(vec![bea_active, secret_bea, secret_witness]));
    assert!(w.seen(&nobody).await.is_empty());
    // Confidential is not a way to reach it from the staff side either: a staff reader of Contract Manager does not see these
    // through this role, which grants nothing to staff.
    let cm = {
        let id =
            w.k.create_user(&w.admin, "cm@northwind.test", "cm@northwind.test", Some("Correct-Horse-9"), &["Contract Manager".to_string()], false)
                .await
                .unwrap();
        let s = w.k.login("legal", "cm@northwind.test", "Correct-Horse-9").await.unwrap();
        w.k.load_ctx(tenant, id, Some(s.token_version), "it".into()).await.unwrap()
    };
    assert!(!w.seen(&cm).await.contains(&secret_ann), "a Contract Manager does not read another's confidential contract");

    // ───────────── the contract's file is theirs to open, and no other's ─────────────
    let file = k.store_file(&system, Some(("Contract", ann_out)), "supply.pdf", "application/pdf", b"%PDF-1.4 supply").await.unwrap();
    let theirs = uid(&json!(file["url"].as_str().unwrap().rsplit('/').next().unwrap()));
    let mut tx = k.db.tenant_tx(tenant).await.unwrap();
    k.set_values_tx(&system, &mut tx, "Contract", ann_out, obj(json!({"document": file["url"]}))).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(k.read_file(&ann, theirs).await.unwrap().2, b"%PDF-1.4 supply");
    assert!(k.read_file(&bea, theirs).await.is_err(), "another counterparty cannot open it");
    assert!(k.read_file(&nobody, theirs).await.is_err());
}
