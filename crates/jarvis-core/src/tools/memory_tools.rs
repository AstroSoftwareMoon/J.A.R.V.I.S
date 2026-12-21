//! Long-term memory tools.

use super::*;
use serde_json::json;

pub(super) fn register(r: &mut ToolRegistry) {
    r.add(Arc::new(Remember));
    r.add(Arc::new(Recall));
    r.add(Arc::new(Forget));
}

struct Remember;

#[async_trait]
impl Tool for Remember {
    fn name(&self) -> String {
        "remember".into()
    }
    fn description(&self) -> String {
        "Store a durable fact about the user or their preferences in long-term memory (persists across \
         sessions). Use when the user tells you something worth remembering or explicitly asks you to."
            .into()
    }
    fn schema(&self) -> Value {
        schema(json!({"fact": {"type": "string", "description": "Self-contained fact, e.g. 'User's dog is called Dum-E'"}}), &["fact"])
    }
    async fn call(&self, args: Value, ctx: &ToolContext) -> Result<ToolOutput> {
        let fact = req_str(&args, "fact")?;
        let id = ctx.memory.lock().unwrap().add(&fact)?;
        Ok(ToolOutput::text(format!("stored as memory #{id}")))
    }
}

struct Recall;

#[async_trait]
impl Tool for Recall {
    fn name(&self) -> String {
        "recall".into()
    }
    fn description(&self) -> String {
        "Search long-term memory for facts matching a query (empty query = most recent).".into()
    }
    fn schema(&self) -> Value {
        schema(json!({"query": {"type": "string"}}), &[])
    }
    async fn call(&self, args: Value, ctx: &ToolContext) -> Result<ToolOutput> {
        let q = arg_str(&args, "query").unwrap_or_default();
        let mem = ctx.memory.lock().unwrap();
        let hits: Vec<Value> = mem
            .search(&q)
            .into_iter()
            .take(20)
            .map(|f| json!({"id": f.id, "fact": f.text, "date": f.created.format("%Y-%m-%d").to_string()}))
            .collect();
        if hits.is_empty() {
            Ok(ToolOutput::text("no matching memories"))
        } else {
            Ok(ToolOutput::json(&hits))
        }
    }
}

struct Forget;

#[async_trait]
impl Tool for Forget {
    fn name(&self) -> String {
        "forget".into()
    }
    fn description(&self) -> String {
        "Delete a memory by its numeric id (see recall).".into()
    }
    fn schema(&self) -> Value {
        schema(json!({"id": {"type": "integer"}}), &["id"])
    }
    async fn call(&self, args: Value, ctx: &ToolContext) -> Result<ToolOutput> {
        let id = arg_f64(&args, "id").ok_or_else(|| anyhow::anyhow!("missing id"))? as u64;
        if ctx.memory.lock().unwrap().remove(id)? {
            Ok(ToolOutput::text(format!("memory #{id} deleted")))
        } else {
            Ok(ToolOutput::error(format!("memory #{id} not found")))
        }
    }
}
