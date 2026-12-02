mod common;

use laractions::{Action, ActionTrace, HasActions, IsActor, args};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::json;

use common::*;

#[laravel::test(app = create)]
async fn it_can_create_an_action_instance(_app: Application) {
    let action = TestAction::create();

    assert_eq!(action.action().foo, "");
}

#[laravel::test(app = create)]
async fn it_can_run_a_standalone_action_with_valid_data(_app: Application) -> laravel::Result<()> {
    let result = TestAction::create()
        .run(json!({ "name": "John Doe", "email": "john@example.com" }))
        .await?;

    assert_eq!(result, "John Doe_john@example.com");

    Ok(())
}

#[laravel::test(app = create)]
async fn it_throws_a_validation_error_for_invalid_data(_app: Application) {
    let error = TestAction::create()
        .run(json!({ "name": "John Doe", "email": "invalid-email" }))
        .await
        .unwrap_err();

    let invalid = error.downcast_ref::<InvalidInput>().expect("a validation error");

    assert!(invalid.errors().contains_key("email"));
}

#[laravel::test(app = create)]
async fn it_validates_and_runs_the_multiply_numbers_action(_app: Application) -> laravel::Result<()> {
    assert_eq!(MultiplyNumbers::create().run(json!({ "a": 5, "b": 3 })).await?, 15.0);

    let error = MultiplyNumbers::create()
        .run(json!({ "a": "five", "b": 3 }))
        .await
        .unwrap_err();

    assert!(error.downcast_ref::<InvalidInput>().unwrap().errors().contains_key("a"));

    Ok(())
}

#[laravel::test(app = create)]
async fn it_runs_with_positional_arguments(_app: Application) -> laravel::Result<()> {
    let result = TestAction::create().run(("Bob", "bob@example.com")).await?;

    assert_eq!(result, "Bob_bob@example.com");

    Ok(())
}

#[laravel::test(app = create)]
async fn it_runs_with_named_arguments(_app: Application) -> laravel::Result<()> {
    let result = TestAction::create()
        .run(args! { name: "Bob", email: "bob@example.com" })
        .await?;

    assert_eq!(result, "Bob_bob@example.com");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_list_is_spread_across_the_parameters(_app: Application) -> laravel::Result<()> {
    let result = TestAction::create().run(vec!["Bob", "bob@example.com"]).await?;

    assert_eq!(result, "Bob_bob@example.com");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_parameter_left_out_arrives_as_none(_app: Application) -> laravel::Result<()> {
    let action = TestActionDefaultValue::create();

    assert_eq!(action.run("Bob").await?, "Bob_bob@example.com");
    assert_eq!(action.run(args! { name: "Alice" }).await?, "Alice_bob@example.com");
    assert_eq!(action.run(("Eve", "eve@example.com")).await?, "Eve_eve@example.com");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_parameter_that_cannot_be_none_names_itself_when_missing(_app: Application) {
    let error = SingleScalar::create().run(()).await.unwrap_err().to_string();

    assert!(error.contains("`file`"), "{error}");
}

#[laravel::test(app = create)]
async fn a_single_array_is_the_whole_argument_of_a_single_array_parameter(_app: Application) -> laravel::Result<()> {
    let result = CreateInvoice::create()
        .run(json!({ "concept": "x", "amount": 10 }))
        .await?;

    assert_eq!(result, "x");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_single_concrete_parameter_is_bound_by_name_or_by_position(_app: Application) -> laravel::Result<()> {
    let address = Address {
        street: "Carrer Major".to_owned(),
        city: "Andorra la Vella".to_owned(),
    };

    let action = Ship::create();

    assert_eq!(
        action.run(json!({ "address": address })).await?,
        "Carrer Major, Andorra la Vella"
    );
    assert_eq!(action.run((address.clone(),)).await?, "Carrer Major, Andorra la Vella");
    assert_eq!(
        action.run(args! { address: address }).await?,
        "Carrer Major, Andorra la Vella"
    );

    Ok(())
}

#[laravel::test(app = create)]
async fn a_single_array_that_matches_no_parameter_explains_itself(_app: Application) -> laravel::Result<()> {
    let action = DataAndOption::create();

    let error = action.run(json!({ "a": "1", "b": "2" })).await.unwrap_err().to_string();

    assert!(
        error.contains("match none of its parameters (data, monitor)"),
        "{error}"
    );
    assert!(error.contains("run(args! { data: .. })"), "{error}");

    assert_eq!(action.run(args! { data: vec!["a", "b"] }).await?, 2);
    assert_eq!(action.run(json!({ "data": ["a"], "monitor": "m" })).await?, 2);

    Ok(())
}

#[laravel::test(app = create)]
async fn with_sets_fields_of_the_action(_app: Application) -> laravel::Result<()> {
    let action = TestAction::create().with(json!({ "foo": "bar" }));

    assert_eq!(action.action().foo, "bar");

    let action = TestAction::create().with(args! { foo: "baz", unknown: 1 });

    assert_eq!(action.action().foo, "baz");

    let action = WithDefaults::create().with(args! { subject: "Hi", copies: 2 });

    assert_eq!(action.run(()).await?, "Hi x2");

    Ok(())
}

#[laravel::test(app = create)]
async fn with_reports_a_value_of_the_wrong_type_when_it_runs(_app: Application) {
    let action = WithDefaults::create().with(args! { copies: "many" });

    assert!(action.run(()).await.is_err());
}

#[laravel::test(app = create)]
async fn services_are_injected_into_handle(_app: Application) -> laravel::Result<()> {
    assert_eq!(Greet::create().run("Edu").await?, "Hello, Edu");

    Ok(())
}

#[laravel::test(app = create)]
async fn on_sets_the_model_and_binds_it_to_the_field_named_after_its_type(_app: Application) -> laravel::Result<()> {
    let entity = create!(Entity { name: "first" }).await?;
    let action = ExtendedTestAction::create().on(&entity);

    assert_eq!(action.action().entity.as_ref().map(|entity| entity.id), Some(entity.id));
    assert_eq!(
        action.get_actionable().map(|model| model.morph.as_str()),
        Some("entity")
    );

    Ok(())
}

#[laravel::test(app = create)]
async fn a_model_the_action_does_not_declare_is_recorded_but_not_bound(_app: Application) -> laravel::Result<()> {
    let entity = create!(Entity { name: "first" }).await?;
    let action = TestAction::create().on(&entity);

    assert!(action.action().entity().is_none());
    assert!(action.get_actionable().is_some());

    Ok(())
}

#[laravel::test(app = create)]
async fn a_model_runs_an_action_by_class(app: Application) -> laravel::Result<()> {
    let _ = app;
    let entity = create!(Entity { name: "first" }).await?;

    let result = entity
        .action::<ExtendedTestAction>()
        .run(json!({ "name": "Alice", "email": "alice@example.com" }))
        .await?;

    assert_eq!(result, "Alice_alice@example.com_ok");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_model_runs_an_action_by_key(_app: Application) -> laravel::Result<()> {
    let entity = create!(Entity { name: "first" }).await?;

    let result = entity
        .action_named("test_action")?
        .run(args! { name: "Bob", email: "bob@example.com" })
        .await?;

    assert_eq!(*result.downcast::<String>().unwrap(), "Bob_bob@example.com");

    let result = entity
        .action_named("extended_test_action")?
        .run(("Bob", "bob@example.com"))
        .await?;

    assert_eq!(*result.downcast::<String>().unwrap(), "Bob_bob@example.com_ok");

    let result = entity.action_named("test_action_default_value")?.run("Bob").await?;

    assert_eq!(*result.downcast::<String>().unwrap(), "Bob_bob@example.com");

    Ok(())
}

#[laravel::test(app = create)]
async fn an_undefined_key_is_an_error(_app: Application) -> laravel::Result<()> {
    let entity = create!(Entity { name: "first" }).await?;

    let error = entity.action_named("missing").err().expect("an error");

    assert!(error.to_string().contains("`missing` is not defined"), "{error}");

    Ok(())
}

#[laravel::test(app = create)]
async fn it_does_not_trace_unless_explicitly_enabled(_app: Application) -> laravel::Result<()> {
    let entity = create!(Entity { name: "silent" }).await?;

    entity
        .action::<TestAction>()
        .run(json!({ "name": "Silent", "email": "no-trace@example.com" }))
        .await?;

    assert_eq!(ActionTrace::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = create)]
async fn it_traces_the_action_when_trace_is_enabled(_app: Application) -> laravel::Result<()> {
    let entity = create!(Entity { name: "traced" }).await?;

    entity
        .action::<TestAction>()
        .trace()
        .run(json!({ "name": "Traced", "email": "yes@example.com" }))
        .await?;

    let traces = ActionTrace::query().get().await?;

    assert_eq!(traces.len(), 1);

    let trace = &traces[0];

    assert!(trace.action.ends_with("TestAction"));
    assert_eq!(trace.target_type.as_deref(), Some("entity"));
    assert_eq!(trace.target_id, Some(entity.id.to_string()));
    assert_eq!(
        trace.params,
        Some(json!({ "name": "Traced", "email": "yes@example.com" }))
    );

    Ok(())
}

#[laravel::test(app = create)]
async fn it_stores_the_actor_and_the_target_when_tracing(_app: Application) -> laravel::Result<()> {
    let entity = create!(Entity { name: "traced" }).await?;
    let member = create!(Member { name: "edu" }).await?;

    member
        .act::<TestAction>()
        .on(&entity)
        .trace()
        .run(("Traced", "yes@example.com"))
        .await?;

    let trace = ActionTrace::query().first().await?.expect("a trace");

    assert_eq!(trace.actor_type.as_deref(), Some("member"));
    assert_eq!(trace.actor_id, Some(member.id.to_string()));
    assert_eq!(trace.target_type.as_deref(), Some("entity"));
    assert_eq!(trace.target_id, Some(entity.id.to_string()));

    Ok(())
}

#[laravel::test(app = create)]
async fn a_failed_run_is_not_traced(_app: Application) {
    let result = TestAction::create()
        .trace()
        .run(json!({ "name": "x", "email": "nope" }))
        .await;

    assert!(result.is_err());
    assert_eq!(ActionTrace::query().count().await.unwrap(), 0);
}
