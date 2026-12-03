//! S8-A-CON against a real PostgreSQL (`FERRUM_CONTRACTS_DASHBOARD_TEST_DATABASE_URL`): the Contracts dashboard installs with Studio and
//! each figure is read with the viewer's own rights: a confidential contract counts only for who may read it, a person the dashboard is
//! not shared with does not find it. Written against gapclose/reports/S8-for-apps.md; not built yet (it builds once S8 is on the platform).

use ferrum_kernel::tenant::NewTenant;
use ferrum_kernel::{Ctx, Db, DbConfig, HookRegistry, Kernel, KernelSettings};
use ferrum_meta::Catalog;
use serde_json::{Value, json};
use uuid::Uuid;

fn url(var: &str, default: &str) -> String {
    std::env::var(var).unwrap_or_else(|_| format!("postgres://ferrum:ferrum@localhost:5432/{default}"))
}

fn ids(v: &Value) -> Vec<String> {
    v["items"].as_array().unwrap().iter().map(|i| i["i"].as_str().unwrap().to_string()).collect()
}

/// The figure of the card keyed `key`, as the text it was given in.
fn figure(v: &Value, key: &str) -> String {
    let item = v["items"].as_array().unwrap().iter().find(|i| i["i"] == key).unwrap_or_else(|| panic!("no item {key}: {v}"));
    item["widget"]["value"].to_string().trim_matches('"').to_string()
}

#[test]
fn contracts_items_install_and_show_with_a_contract_managers_rights() {
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().thread_stack_size(16 << 20).build().unwrap();
    rt.block_on(async { tokio::spawn(scenario()).await.unwrap() });
}

async fn scenario() {
    let db_url = url("FERRUM_CONTRACTS_DASHBOARD_TEST_DATABASE_URL", "ferrum_contracts_dashboard_test");
    let db = Db::connect(DbConfig { url: db_url, max_connections: 16, ..Default::default() }).await.expect("connect");
    sqlx::raw_sql("drop schema if exists public cascade; create schema public;").execute(&db.pool).await.expect("reset");
    let mut packages = ferrum_domain::packages().expect("platform packages");
    let have: Vec<String> = packages.iter().map(|p| p.name().to_string()).collect();
    packages.extend(
        ferrum_app_contracts::packages().expect("app packages").into_iter().filter(|p| p.manifest.depends.iter().all(|d| have.contains(d) || d == "contracts")),
    );
    let studio_pkgs = ferrum_studio::packages().expect("studio packages");
    packages.extend(studio_pkgs.clone());
    let catalog = Catalog::from_packages(packages).expect("catalog: a bad studio item fails here, naming it");
    let mut hooks = HookRegistry::default();
    ferrum_domain::register(&mut hooks);
    let names: Vec<String> = ferrum_app_contracts::packages().unwrap().iter().map(|p| p.name().to_string()).collect();
    hooks.app("contracts", &names, ferrum_app_contracts::register);
    hooks.own("contracts", &names);
    let studio: Vec<String> = studio_pkgs.iter().map(|p| p.name().to_string()).collect();
    hooks.app("studio", &studio, ferrum_studio::register).own("studio", &studio);
    // The dashboard's built-in report chart reads the app's own report, so the app's reports are registered as the server does.
    for source in ferrum_app_contracts::reports() {
        ferrum_domain::reports::add_source(source);
    }
    let k = Kernel::boot(db, catalog, hooks, KernelSettings::default(), None).await.expect("boot");
    ferrum_domain::maintenance(&k).await.expect("partitions");
    let tenant = k
        .create_tenant(NewTenant {
            slug: "legal".into(),
            name: "Northwind Legal".into(),
            admin_email: "admin@northwind.test".into(),
            admin_password: "Correct-Horse-9".into(),
            admin_name: None,
            packages: vec!["contracts".into(), "studio".into()],
            settings: Some(json!({"timezone": "UTC"})),
        })
        .await
        .expect("tenant: the install is the first check of every shipped item");
    let session = k.login("legal", "admin@northwind.test", "Correct-Horse-9").await.expect("login");
    let admin = k.load_ctx(tenant, session.user, Some(session.token_version), "it".into()).await.expect("ctx");
    let user = |email: &'static str, roles: &'static [&'static str]| {
        let (k, admin) = (k.clone(), admin.clone());
        async move {
            let roles: Vec<String> = roles.iter().map(|r| r.to_string()).collect();
            let id = k.create_user(&admin, email, email, Some("Correct-Horse-9"), &roles, false).await.expect("user");
            let s = k.login("legal", email, "Correct-Horse-9").await.expect("login");
            k.load_ctx(tenant, id, Some(s.token_version), "it".into()).await.expect("ctx")
        }
    };
    // Studio's own roles let a person open its pages; the dashboard is shared with the Contracts roles.
    let cm = user("cm@northwind.test", &["Contract Manager", "Studio User"]).await;
    let outsider = user("outsider@northwind.test", &["Studio User"]).await;

    let mine = ferrum_studio::builder::list(&k, &admin, "Dashboard", None, None, Some("contracts")).await.expect("list");
    assert_eq!(mine["rows"].as_array().map(|r| r.len()), Some(1), "one shipped dashboard: {mine}");
    let id: Uuid = mine["rows"][0]["id"].as_str().unwrap().parse().unwrap();

    // Contracts, moved to their state as Sign and the upkeep do; one of them confidential and not the manager's.
    let system = Ctx::system(tenant, k.registry.schema(tenant).await.unwrap());
    let make = |title: &'static str, status: &'static str, confidential: bool| {
        let (k, admin, system) = (k.clone(), admin.clone(), system.clone());
        async move {
            let made = k
                .insert(
                    &admin,
                    "Contract",
                    json!({"title": title, "counterparty_name": "Globex", "counterparty_email": "legal@globex.test", "confidential": confidential,
                           "starts_on": "2026-01-01", "ends_on": "2027-12-31"})
                    .as_object()
                    .cloned()
                    .unwrap(),
                )
                .await
                .expect("contract");
            let contract: Uuid = made["id"].as_str().unwrap().parse().unwrap();
            let mut tx = k.db.tenant_tx(tenant).await.unwrap();
            k.set_values_tx(&system, &mut tx, "Contract", contract, json!({"status": status}).as_object().cloned().unwrap()).await.unwrap();
            tx.commit().await.unwrap();
        }
    };
    make("Out for signature", "Out for Signature", false).await;
    make("Active one", "Active", false).await;
    make("Active secret", "Active", true).await;

    // The manager sees every widget, and counts what they may read: the confidential contract is not theirs.
    let all = ferrum_studio::builder::dashboard_read(&k, &cm, id, &serde_json::Map::new(), false).await.expect("the manager opens it");
    assert_eq!(ids(&all).len(), 9, "{:?}", ids(&all));
    assert_eq!(figure(&all, "signing"), "1");
    assert_eq!(figure(&all, "active"), "1", "a confidential contract counts only for who may read it");
    let whole = ferrum_studio::builder::dashboard_read(&k, &admin, id, &serde_json::Map::new(), false).await.expect("the administrator opens it");
    assert_eq!(figure(&whole, "active"), "2", "the administrator reads both");

    // Someone it is not shared with does not find it at all.
    let none = ferrum_studio::builder::dashboard_read(&k, &outsider, id, &serde_json::Map::new(), false).await;
    assert!(none.is_err() && format!("{none:?}").contains("NotFound"), "{none:?}");
}
