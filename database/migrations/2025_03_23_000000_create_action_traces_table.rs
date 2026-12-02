use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("action_traces", |table| {
            table.id();
            table.string("actor_type").nullable();
            table.string("actor_id").nullable();
            table.string("target_type").nullable();
            table.string("target_id").nullable();
            table.string("action");
            table.json("params").nullable();
            table.timestamps();

            table.index(["actor_type", "actor_id"]);
            table.index(["target_type", "target_id"]);
        })
        .await
}
