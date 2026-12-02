mod common;

use laractions::{Action, ActionJob, ActionTrace, Arguments, HasActions, Reference, args};
use laravel::model::{ModelNotFound, create};
use laravel::queue;
use laravel::testing::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::json;

use common::logs::Capture;
use common::*;

#[laravel::test(app = create)]
async fn dispatch_pushes_one_job_that_carries_the_action(_app: Application) -> laravel::Result<()> {
    let jobs = queue::fake();

    TestAction::create()
        .dispatch(json!({ "name": "Alice", "email": "alicex@example.com" }))
        .await?;

    jobs.assert_pushed_times::<ActionJob>(1);
    jobs.assert_pushed_where::<ActionJob>(|job| {
        job.action.ends_with("TestAction")
            && job.arguments == Arguments::Array(json!({ "name": "Alice", "email": "alicex@example.com" }))
            && job.tries == 1
            && job.actionable.is_none()
    });

    Ok(())
}

#[laravel::test(app = create)]
async fn the_action_declares_its_queue_delay_and_tries(_app: Application) -> laravel::Result<()> {
    let jobs = queue::fake();
    let entity = create!(Entity { name: "first" }).await?;

    entity.action::<RenameEntity>().dispatch("second").await?;

    jobs.assert_pushed_where::<ActionJob>(|job| {
        job.queue() == "renames" && job.delay() == 30.seconds() && job.tries == 3
    });

    Ok(())
}

#[laravel::test(app = create)]
async fn it_can_set_the_queue_delay_and_tries(_app: Application) -> laravel::Result<()> {
    let jobs = queue::fake();

    TestAction::create()
        .queue("high")
        .delay(30)
        .retry(3)
        .dispatch(("Alice", "alice@example.com"))
        .await?;

    jobs.assert_pushed_where::<ActionJob>(|job| job.queue() == "high" && job.delay() == 30.seconds() && job.tries == 3);

    Ok(())
}

#[laravel::test(app = create)]
async fn the_job_carries_the_model_by_its_key(_app: Application) -> laravel::Result<()> {
    let jobs = queue::fake();
    let entity = create!(Entity { name: "first" }).await?;

    entity.action::<RenameEntity>().dispatch("second").await?;

    jobs.assert_pushed_where::<ActionJob>(|job| {
        job.actionable
            == Some(Reference {
                morph: "entity".to_owned(),
                key: json!(entity.id),
            })
    });

    Ok(())
}

#[laravel::test(app = create)]
async fn the_job_carries_what_with_set(_app: Application) -> laravel::Result<()> {
    let jobs = queue::fake();

    WithDefaults::create()
        .with(args! { subject: "Hi", copies: 4 })
        .dispatch(())
        .await?;

    jobs.assert_pushed_where::<ActionJob>(|job| job.state == json!({ "subject": "Hi", "copies": 4 }));

    Ok(())
}

#[laravel::test(app = create)]
async fn the_sync_driver_runs_the_action_where_it_is_dispatched(_app: Application) -> laravel::Result<()> {
    let entity = create!(Entity { name: "first" }).await?;

    entity.action::<RenameEntity>().dispatch("second").await?;

    let reloaded = Entity::query().first().await?.expect("the entity");

    assert_eq!(reloaded.name, "second");

    Ok(())
}

#[laravel::test(app = create)]
async fn the_sync_driver_returns_the_validation_error(_app: Application) {
    let error = TestAction::create()
        .dispatch(json!({ "name": "Alice", "email": "invalid-email" }))
        .await
        .unwrap_err();

    assert!(error.downcast_ref::<InvalidInput>().is_some(), "{error}");
}

#[laravel::test(app = create)]
async fn the_job_runs_the_action_and_loads_the_model_again(app: Application) -> laravel::Result<()> {
    let jobs = queue::fake();
    let entity = create!(Entity { name: "first" }).await?;

    entity.action::<RenameEntity>().dispatch("second").await?;
    drop(jobs);

    let job = ActionJob {
        action: RenameEntity::NAME.to_owned(),
        state: json!({}),
        arguments: Arguments::Positional(vec![json!("third")]),
        actionable: Some(Reference {
            morph: "entity".to_owned(),
            key: json!(entity.id),
        }),
        actor: None,
        tries: 3,
        logging: false,
        tracing: false,
    };

    app.job(job).await.assert_succeeded();

    assert_eq!(Entity::query().first().await?.expect("the entity").name, "third");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_deleted_model_fails_the_job(app: Application) {
    let job = ActionJob {
        action: RenameEntity::NAME.to_owned(),
        state: json!({}),
        arguments: Arguments::Positional(vec![json!("third")]),
        actionable: Some(Reference {
            morph: "entity".to_owned(),
            key: json!(404),
        }),
        actor: None,
        tries: 1,
        logging: false,
        tracing: false,
    };

    app.job(job).await.assert_failed_with::<ModelNotFound>();
}

#[laravel::test(app = create)]
async fn an_unregistered_action_fails_the_job(app: Application) {
    let job = ActionJob {
        action: "nobody.registered.this".to_owned(),
        state: json!({}),
        arguments: Arguments::Positional(Vec::new()),
        actionable: None,
        actor: None,
        tries: 1,
        logging: false,
        tracing: false,
    };

    app.job(job).await.assert_failed_with::<laractions::ActionError>();
}

#[laravel::test(app = create)]
async fn a_queued_action_is_traced_with_its_actor(_app: Application) -> laravel::Result<()> {
    let member = create!(Member { name: "edu" }).await?;

    TestAction::create()
        .actor(&member)
        .trace()
        .dispatch(("Traced", "yes@example.com"))
        .await?;

    let trace = ActionTrace::query().first().await?.expect("a trace");

    assert_eq!(trace.actor_type.as_deref(), Some("member"));
    assert_eq!(
        trace.params,
        Some(json!({ "name": "Traced", "email": "yes@example.com" }))
    );

    Ok(())
}

#[laravel::test(app = create)]
async fn logging_a_dispatch_is_opt_in(_app: Application) -> laravel::Result<()> {
    let (log, _guard) = Capture::start();

    TestAction::create().dispatch(("Quiet", "quiet@example.com")).await?;

    assert!(!log.contains("Dispatching job"));

    TestAction::create()
        .enable_logging()
        .queue("emails")
        .retry(2)
        .dispatch(("Loud", "loud@example.com"))
        .await?;

    assert!(log.contains("[Action: "), "{:?}", log.lines());
    assert!(log.contains("Dispatching job."));
    assert!(log.contains("queue=\"emails\""));
    assert!(log.contains("tries=2"));

    Ok(())
}

#[laravel::test(app = create)]
async fn an_action_can_log_from_handle(_app: Application) -> laravel::Result<()> {
    let (log, _guard) = Capture::start();

    assert_eq!(Logs::create().run(()).await?, "done");
    assert!(
        log.contains("[Action: ") && log.contains("Logs] handled"),
        "{:?}",
        log.lines()
    );

    Ok(())
}

#[laravel::test(app = create)]
async fn a_failed_job_is_logged(_app: Application) {
    let (log, _guard) = Capture::start();
    let job = ActionJob {
        action: TestAction::NAME.to_owned(),
        state: json!({}),
        arguments: Arguments::Positional(vec![json!("Alice"), json!("alice@example.com")]),
        actionable: None,
        actor: None,
        tries: 1,
        logging: false,
        tracing: false,
    };

    job.failed(&laravel::Error::msg("Test failure")).await;

    assert!(log.contains("Job failed: Test failure"), "{:?}", log.lines());
}
