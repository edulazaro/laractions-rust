mod common;

use laractions::Action;
use laravel::db;
use laravel::testing::prelude::*;

use common::*;

async fn failed_jobs() -> i64 {
    db::table("failed_jobs").count().await.expect("the failed_jobs table") as i64
}

async fn pending_jobs() -> i64 {
    db::table("jobs").count().await.expect("the jobs table") as i64
}

#[laravel::test(app = worker)]
async fn the_worker_retries_up_to_the_tries_the_dispatch_asked_for(app: Application) -> laravel::Result<()> {
    Flaky::create()
        .with(laractions::args! { key: "retry-3", fail_until: 2 })
        .retry(3)
        .dispatch(())
        .await?;

    assert_eq!(pending_jobs().await, 1);

    app.command("queue:work --stop-when-empty").await.assert_successful();

    assert_eq!(flaky_runs("retry-3"), 3);
    assert_eq!(pending_jobs().await, 0);
    assert_eq!(failed_jobs().await, 0);

    Ok(())
}

#[laravel::test(app = worker)]
async fn the_job_fails_for_good_when_the_tries_run_out(app: Application) -> laravel::Result<()> {
    Flaky::create()
        .with(laractions::args! { key: "retry-2", fail_until: 9 })
        .retry(2)
        .dispatch(())
        .await?;

    app.command("queue:work --stop-when-empty").await;

    assert_eq!(flaky_runs("retry-2"), 2);
    assert_eq!(pending_jobs().await, 0);
    assert_eq!(failed_jobs().await, 1);

    Ok(())
}

#[laravel::test(app = worker)]
async fn an_action_runs_once_by_default(app: Application) -> laravel::Result<()> {
    Flaky::create()
        .with(laractions::args! { key: "once", fail_until: 9 })
        .dispatch(())
        .await?;

    app.command("queue:work --stop-when-empty").await;

    assert_eq!(flaky_runs("once"), 1);
    assert_eq!(failed_jobs().await, 1);

    Ok(())
}

#[laravel::test(app = worker)]
async fn the_worker_loads_the_model_again(app: Application) -> laravel::Result<()> {
    let entity = laravel::model::create!(Entity { name: "first" }).await?;

    laractions::HasActions::action::<RenameEntity>(&entity)
        .delay(0)
        .dispatch("second")
        .await?;

    app.command("queue:work --stop-when-empty --queue=renames")
        .await
        .assert_successful();

    assert_eq!(Entity::query().first().await?.expect("the entity").name, "second");

    Ok(())
}
