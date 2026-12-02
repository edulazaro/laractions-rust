mod common;

use std::path::{Path, PathBuf};

use laractions::console::{GenerateError, generate};
use laravel::testing::prelude::*;

use common::*;

/// A directory of its own for the files a command writes.
fn directory(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("laractions-{}-{name}", std::process::id()));

    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(path.join("src")).expect("a source directory");

    path
}

fn application(base: &Path) -> Application {
    configure()
        .with_env("APP_BASE_PATH", base.to_string_lossy().to_string())
        .create()
}

fn read(base: &Path, path: &str) -> String {
    std::fs::read_to_string(base.join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

const ACTION: &str = "use laractions::action;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct SendEmail {}

#[action]
impl SendEmail {
    async fn handle(&self) -> laravel::Result<()> {
        // Implement action logic here

        Ok(())
    }
}
";

const MODEL_ACTION: &str = "use laractions::action;
use serde::{Deserialize, Serialize};

use crate::models::User;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct SendEmail {
    #[serde(skip)]
    #[allow(dead_code)]
    user: Option<User>,
}

#[action(model = User)]
impl SendEmail {
    async fn handle(&self) -> laravel::Result<()> {
        // Implement action logic for user here

        Ok(())
    }
}
";

#[laravel::test]
async fn make_action_writes_the_action_from_its_stub() {
    let base = directory("plain");
    let app = application(&base);

    app.command("make:action SendEmail")
        .await
        .assert_successful()
        .assert_error_output_contains("Action [src/actions/send_email.rs] created successfully.");

    assert_eq!(read(&base, "src/actions/send_email.rs"), ACTION);
    assert_eq!(read(&base, "src/actions/mod.rs"), "pub mod send_email;\n");
}

#[laravel::test]
async fn make_action_writes_a_model_action_into_a_folder_named_after_the_model() {
    let base = directory("model");
    let app = application(&base);

    app.command("make:action SendEmail --model=User")
        .await
        .assert_successful();

    assert_eq!(read(&base, "src/actions/user/send_email.rs"), MODEL_ACTION);
    assert_eq!(read(&base, "src/actions/mod.rs"), "pub mod user;\n");
    assert_eq!(read(&base, "src/actions/user/mod.rs"), "pub mod send_email;\n");
}

#[laravel::test]
async fn make_action_accepts_a_full_model_path_and_a_name_in_either_case() {
    let base = directory("path");
    let app = application(&base);

    app.command("make:action send_invoice --model=crate::billing::Invoice")
        .await
        .assert_successful();

    let file = read(&base, "src/actions/invoice/send_invoice.rs");

    assert!(file.contains("use crate::billing::Invoice;"), "{file}");
    assert!(file.contains("pub struct SendInvoice {"), "{file}");
    assert!(file.contains("invoice: Option<Invoice>,"), "{file}");
    assert!(file.contains("#[action(model = Invoice)]"), "{file}");
}

#[laravel::test]
async fn make_action_keeps_folders_in_the_name() {
    let base = directory("folders");
    let app = application(&base);

    app.command("make:action Billing/SendInvoice").await.assert_successful();
    app.command("make:action Billing/ChargeCard").await.assert_successful();

    assert!(read(&base, "src/actions/billing/send_invoice.rs").contains("pub struct SendInvoice {}"));
    assert_eq!(read(&base, "src/actions/mod.rs"), "pub mod billing;\n");
    assert_eq!(
        read(&base, "src/actions/billing/mod.rs"),
        "pub mod send_invoice;\npub mod charge_card;\n"
    );
}

#[laravel::test]
async fn make_action_keeps_the_name_it_is_given() {
    let base = directory("suffix");
    let app = application(&base);

    app.command("make:action SendEmailAction").await.assert_successful();

    assert!(read(&base, "src/actions/send_email_action.rs").contains("pub struct SendEmailAction {}"));
}

#[laravel::test]
async fn make_action_does_not_overwrite_an_action() {
    let base = directory("exists");
    let app = application(&base);

    app.command("make:action SendEmail").await.assert_successful();
    std::fs::write(base.join("src/actions/send_email.rs"), "// edited").unwrap();

    app.command("make:action SendEmail")
        .await
        .assert_failed()
        .assert_error_output_contains("Action already exists.");

    assert_eq!(read(&base, "src/actions/send_email.rs"), "// edited");
    assert_eq!(read(&base, "src/actions/mod.rs"), "pub mod send_email;\n");
}

#[laravel::test]
async fn make_action_says_when_the_module_is_not_declared() {
    let base = directory("declared");
    let app = application(&base);

    std::fs::write(base.join("src/lib.rs"), "pub mod models;\n").unwrap();

    app.command("make:action SendEmail")
        .await
        .assert_output_contains("Declare the module in src/lib.rs: pub mod actions;");

    std::fs::write(base.join("src/lib.rs"), "pub mod models;\npub mod actions;\n").unwrap();

    app.command("make:action ChargeCard")
        .await
        .assert_output_missing("Declare the module");
}

#[test]
fn generate_refuses_an_empty_name() {
    let base = directory("empty");

    assert_eq!(generate(&base, "//", None), Err(GenerateError::EmptyName));
}

#[laravel::test(app = create)]
async fn list_actions_lists_the_registered_actions(app: Application) {
    app.command("list:actions")
        .await
        .assert_successful()
        .assert_error_output_contains("Available Actions:")
        .assert_output_contains("- tests.flaky")
        .assert_output_contains("TestAction");
}
