use laravel::model::{create, model};
use laravel::time::Timestamp;
use serde_json::{Map, Value};

use crate::action::Reference;

/// A row of `action_traces`: who ran which action on what, with which arguments.
#[model]
pub struct ActionTrace {
    pub id: i64,
    pub actor_type: Option<String>,
    pub actor_id: Option<String>,
    pub target_type: Option<String>,
    pub target_id: Option<String>,
    pub action: String,
    pub params: Option<Value>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

pub(crate) async fn record(
    action: &str,
    actor: Option<&Reference>,
    target: Option<&Reference>,
    params: &Map<String, Value>,
) -> laravel::Result<()> {
    let params = Some(Value::Object(params.clone()));

    create!(ActionTrace {
        actor_type: actor.map(|actor| actor.morph.clone()),
        actor_id: actor.map(Reference::key_text),
        target_type: target.map(|target| target.morph.clone()),
        target_id: target.map(Reference::key_text),
        action,
        params,
    })
    .await?;

    Ok(())
}
