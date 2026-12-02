#![allow(dead_code)]

pub mod logs;

use std::collections::BTreeMap;
use std::sync::Mutex;

use laractions::{Action, HasActions, IsActor, LaractionsServiceProvider, action, actions};
use laravel::container::Inject;
use laravel::foundation::ApplicationBuilder;
use laravel::model::model;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A model the actions work on. Its table is created by `tests/database/migrations`, which is read
/// at compile time: touch `tests/common/mod.rs` after adding a migration.
#[model]
pub struct Entity {
    pub id: i64,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A model that performs actions.
#[model]
pub struct Member {
    pub id: i64,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl HasActions for Entity {
    fn actions() -> laractions::Actions {
        actions! {
            "test_action" => TestAction,
            "extended_test_action" => ExtendedTestAction,
            "test_action_default_value" => TestActionDefaultValue,
        }
    }
}

impl IsActor for Member {}

/// A service an action receives with `Inject`.
pub struct Greeter;

impl Greeter {
    pub fn greet(&self, name: &str) -> String {
        format!("Hello, {name}")
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct TestAction {
    #[serde(skip)]
    pub entity: Option<Entity>,
    pub foo: String,
}

#[action(rules(name = "required|string", email = "required|string|email"))]
impl TestAction {
    async fn handle(&self, name: String, email: String) -> String {
        format!("{name}_{email}")
    }
}

impl TestAction {
    pub fn entity(&self) -> Option<&Entity> {
        self.entity.as_ref()
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ExtendedTestAction {
    #[serde(skip)]
    pub entity: Option<Entity>,
}

#[action(model = Entity, rules(name = "required|string", email = "required|string|email"))]
impl ExtendedTestAction {
    async fn handle(&self, name: String, email: String) -> String {
        format!("{name}_{email}_ok")
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct TestActionDefaultValue {}

#[action]
impl TestActionDefaultValue {
    async fn handle(&self, name: String, email: Option<String>) -> String {
        format!("{name}_{}", email.unwrap_or_else(|| "bob@example.com".to_owned()))
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct MultiplyNumbers {}

#[action(rules(a = "required|numeric", b = "required|numeric"))]
impl MultiplyNumbers {
    async fn handle(&self, a: f64, b: f64) -> f64 {
        a * b
    }
}

/// A model action: `entity` is bound by `on`, and by the worker from the key in the payload.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct RenameEntity {
    #[serde(skip)]
    pub entity: Option<Entity>,
}

#[action(model = Entity, queue = "renames", tries = 3, delay = 30)]
impl RenameEntity {
    async fn handle(&self, name: String) -> laravel::Result<String> {
        let mut entity = self.entity.clone().expect("the action runs on an entity");

        laravel::model::update!(entity { name: name.clone() }).await?;

        Ok(name)
    }
}

/// The whole array is the argument.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct CreateInvoice {}

#[action]
impl CreateInvoice {
    async fn handle(&self, attributes: Value) -> String {
        attributes["concept"].as_str().unwrap_or_default().to_owned()
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct SingleScalar {}

#[action]
impl SingleScalar {
    async fn handle(&self, file: String) -> String {
        file
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Address {
    pub street: String,
    pub city: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Ship {}

#[action]
impl Ship {
    async fn handle(&self, address: Address) -> String {
        format!("{}, {}", address.street, address.city)
    }
}

/// Two parameters, the first a whole array: calling it with one array leaves `data` empty.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct DataAndOption {}

#[action]
impl DataAndOption {
    async fn handle(&self, data: Vec<String>, monitor: Option<String>) -> usize {
        data.len() + usize::from(monitor.is_some())
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Greet {}

#[action]
impl Greet {
    async fn handle(&self, name: String, greeter: Inject<Greeter>) -> String {
        greeter.greet(&name)
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct WithDefaults {
    pub subject: String,
    pub copies: u32,
}

#[action]
impl WithDefaults {
    async fn handle(&self) -> String {
        format!("{} x{}", self.subject, self.copies)
    }
}

/// How many times each flaky action ran, by its key.
static FLAKY_RUNS: Mutex<BTreeMap<String, u32>> = Mutex::new(BTreeMap::new());

pub fn flaky_runs(key: &str) -> u32 {
    FLAKY_RUNS.lock().unwrap().get(key).copied().unwrap_or(0)
}

/// Fails its first `fail_until` runs.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Flaky {
    pub key: String,
    pub fail_until: u32,
}

#[action(name = "tests.flaky")]
impl Flaky {
    async fn handle(&self) -> laravel::Result<u32> {
        let run = {
            let mut runs = FLAKY_RUNS.lock().unwrap();
            let run = runs.entry(self.key.clone()).or_default();

            *run += 1;
            *run
        };

        if run <= self.fail_until {
            return Err(laravel::Error::msg(format!("run {run} failed")));
        }

        Ok(run)
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Logs {}

#[action]
impl Logs {
    async fn handle(&self) -> String {
        self.log("handled");

        "done".to_owned()
    }
}

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("CACHE_STORE", "memory"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("DB_CONNECTION", "sqlite"),
            ("QUEUE_CONNECTION", "sync"),
        ])
        .with_services(|app| {
            app.instance(Greeter);
        })
        .with_migrations(laravel::db::migrations!("tests/database/migrations"))
        .with_providers(|providers| {
            providers.add(LaractionsServiceProvider::new().with_migrations());
        })
        .refresh_database()
}

pub fn create() -> Application {
    configure().create()
}

/// An application whose queue is the database, so a worker can process it.
pub fn worker() -> Application {
    configure().with_env("QUEUE_CONNECTION", "database").create()
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Signup {}

#[action(rules(
    name = "required|string|min:3|max:8",
    age = "required|integer|min:18|max:99",
    plan = "required|in:free,pro",
    nickname = "nullable|string|between:2,4",
    tags = "array|max:2",
    terms = "accepted",
))]
impl Signup {
    async fn handle(
        &self,
        name: String,
        age: u32,
        plan: String,
        nickname: Option<String>,
        tags: Option<Vec<String>>,
        terms: bool,
    ) -> String {
        format!("{name} {age} {plan} {nickname:?} {tags:?} {terms}")
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Unsupported {}

#[action(rules(id = "required|exists:users,id"))]
impl Unsupported {
    async fn handle(&self, id: i64) -> i64 {
        id
    }
}
