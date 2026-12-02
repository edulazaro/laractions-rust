mod common;

use laractions::{Action, ActionError};
use laravel::testing::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::{Value, json};

use common::*;

fn valid() -> Value {
    json!({ "name": "Edu", "age": 30, "plan": "pro", "nickname": null, "tags": ["a"], "terms": true })
}

async fn errors(input: Value) -> Vec<String> {
    let error = Signup::create().run(input).await.unwrap_err();

    error
        .downcast_ref::<InvalidInput>()
        .expect("a validation error")
        .errors()
        .keys()
        .cloned()
        .collect()
}

#[laravel::test(app = create)]
async fn a_valid_signup_passes(_app: Application) -> laravel::Result<()> {
    assert!(Signup::create().run(valid()).await?.starts_with("Edu 30 pro"));

    Ok(())
}

#[laravel::test(app = create)]
async fn string_rules_check_the_length(_app: Application) {
    let mut input = valid();

    input["name"] = json!("Ed");
    assert_eq!(errors(input.clone()).await, ["name"]);

    input["name"] = json!("Eduardo Lazaro");
    assert_eq!(errors(input).await, ["name"]);
}

#[laravel::test(app = create)]
async fn numeric_rules_check_the_value(_app: Application) {
    let mut input = valid();

    input["age"] = json!(12);
    assert_eq!(errors(input.clone()).await, ["age"]);

    input["age"] = json!(1.5);
    assert_eq!(errors(input).await, ["age"]);
}

#[laravel::test(app = create)]
async fn in_between_nullable_array_and_accepted(_app: Application) {
    let mut input = valid();

    input["plan"] = json!("gold");
    assert_eq!(errors(input.clone()).await, ["plan"]);

    input["plan"] = json!("free");
    input["nickname"] = json!("x");
    assert_eq!(errors(input.clone()).await, ["nickname"]);

    input["nickname"] = json!("ed");
    input["tags"] = json!(["a", "b", "c"]);
    assert_eq!(errors(input.clone()).await, ["tags"]);

    input["tags"] = json!("a");
    assert_eq!(errors(input.clone()).await, ["tags"]);

    input["tags"] = json!(["a"]);
    input["terms"] = json!(false);
    assert_eq!(errors(input).await, ["terms"]);
}

#[laravel::test(app = create)]
async fn a_missing_required_argument_is_reported_by_name(_app: Application) {
    let mut input = valid();

    input.as_object_mut().unwrap().remove("name");

    assert_eq!(errors(input).await, ["name"]);
}

#[laravel::test(app = create)]
async fn a_rule_the_validator_cannot_express_is_an_error(_app: Application) {
    let error = Unsupported::create().run(1).await.unwrap_err();

    assert!(error.downcast_ref::<ActionError>().is_some(), "{error}");
    assert!(error.to_string().contains("exists:users,id"), "{error}");
}
