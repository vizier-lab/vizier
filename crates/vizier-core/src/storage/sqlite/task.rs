use anyhow::{Result, bail};

use crate::{
    schema::{AgentId, Requester, Task, TaskSchedule},
    storage::{
        sql::{self, SqlValue, params},
        sqlite::{SqlStorage, insert_statement, opt_text, text, update_statement},
        task::TaskStorage,
    },
    time::{parse_stored, stored},
};

/// Every column but `id`, in the order [`values`] gives them.
const COLUMNS: [&str; 12] = [
    "agent_id",
    "slug",
    "is_active",
    "title",
    "instruction",
    "schedule_kind",
    "schedule_cron",
    "schedule_at",
    "requester_kind",
    "requester_id",
    "last_executed_at",
    "created_at",
];

/// Who asked, as the two columns every table that records it has.
pub(crate) fn requester_columns(requester: &Requester) -> (&'static str, &str) {
    match requester {
        Requester::User(identity) => ("user", identity),
        Requester::Agent(agent_id) => ("agent", agent_id),
    }
}

pub(crate) fn requester_from(kind: &str, id: String) -> Result<Requester> {
    Ok(match kind {
        "user" => Requester::User(id),
        "agent" => Requester::Agent(id),
        other => bail!("unknown requester kind '{other}'"),
    })
}

fn values(id: &str, task: &Task) -> Vec<SqlValue> {
    let (kind, cron, once) = match &task.schedule {
        TaskSchedule::CronTask(cron) => ("cron", Some(cron.clone()), None),
        TaskSchedule::OneTimeTask(at) => ("once", None, Some(stored(*at))),
    };
    let (requester_kind, requester_id) = requester_columns(&task.requester);
    vec![
        text(id),
        text(&task.agent_id),
        text(&task.slug),
        SqlValue::Integer(task.is_active as i64),
        text(&task.title),
        text(&task.instruction),
        text(kind),
        opt_text(cron),
        opt_text(once),
        text(requester_kind),
        text(requester_id),
        opt_text(task.last_executed_at.map(stored)),
        text(stored(task.timestamp)),
    ]
}

/// Insert or replace one schedule.
pub(crate) fn write_row(conn: &sql::Connection<'_>, table: &str, id: &str, task: &Task) -> Result<()> {
    let replace = COLUMNS.map(|c| format!("{c} = excluded.{c}")).join(", ");
    conn.execute(
        &format!("{} ON CONFLICT (id) DO UPDATE SET {replace}", insert_statement(table, &COLUMNS)),
        values(id, task),
    )?;
    Ok(())
}

/// Replace a stored schedule, saying whether there was one.
pub(crate) fn update_row(conn: &sql::Connection<'_>, id: &str, task: &Task) -> Result<bool> {
    Ok(conn.execute(&update_statement("task", &COLUMNS), values(id, task))? > 0)
}

/// The schedules `filter` finds. A row that no longer reads is left out.
fn load(conn: &sql::Connection<'_>, filter: &str, args: Vec<SqlValue>) -> Result<Vec<Task>> {
    let rows = conn.query_all(&format!("SELECT {} FROM task {filter}", COLUMNS.join(", ")), args)?;
    let read = |row: &sql::Row| -> Result<Task> {
        let kind: String = row.get(5)?;
        let schedule = match kind.as_str() {
            "cron" => TaskSchedule::CronTask(row.get(6)?),
            _ => TaskSchedule::OneTimeTask(parse_stored(&row.get::<_, String>(7)?)?),
        };
        let requester: String = row.get(8)?;
        let executed: Option<String> = row.get(10)?;
        Ok(Task {
            agent_id: row.get(0)?,
            slug: row.get(1)?,
            is_active: row.get::<_, i64>(2)? != 0,
            title: row.get(3)?,
            instruction: row.get(4)?,
            schedule,
            requester: requester_from(&requester, row.get(9)?)?,
            last_executed_at: executed.as_deref().map(parse_stored).transpose()?,
            timestamp: parse_stored(&row.get::<_, String>(11)?)?,
        })
    };
    Ok(rows.iter().filter_map(|row| read(row).ok()).collect())
}

fn task_id(agent_id: &str, slug: &str) -> String {
    format!("{agent_id}/{slug}")
}

#[async_trait::async_trait]
impl TaskStorage for SqlStorage {
    async fn save_task(&self, task: Task) -> Result<()> {
        let conn = self.conn.lock()?;
        write_row(&conn, "task", &task_id(&task.agent_id, &task.slug), &task)
    }

    async fn delete_task(&self, agent_id: AgentId, slug: String) -> Result<()> {
        let id = format!("{}/{}", agent_id, slug);
        let conn = self.conn.lock()?;
        conn.execute("DELETE FROM task WHERE id = ?1", params![id])?;
        // The task's runs go with it, which is also what stops a new task reusing a
        // freed slug from inheriting the deleted one's history.
        conn.execute(
            "DELETE FROM task_run WHERE agent_id = ?1 AND task_slug = ?2",
            params![agent_id, slug],
        )?;
        Ok(())
    }

    async fn get_task_list(
        &self,
        agent_id: Option<AgentId>,
        is_active: Option<bool>,
    ) -> Result<Vec<Task>> {
        let mut conditions: Vec<String> = Vec::new();
        let mut args: Vec<SqlValue> = Vec::new();
        if let Some(agent_id) = agent_id {
            args.push(text(agent_id));
            conditions.push(format!("agent_id = ?{}", args.len()));
        }
        if let Some(active) = is_active {
            args.push(SqlValue::Integer(active as i64));
            conditions.push(format!("is_active = ?{}", args.len()));
        }
        let filter = if conditions.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", conditions.join(" AND "))
        };
        let conn = self.conn.lock()?;
        load(&conn, &filter, args)
    }

    async fn get_task(&self, agent_id: AgentId, slug: String) -> Result<Option<Task>> {
        let conn = self.conn.lock()?;
        Ok(load(&conn, "WHERE id = ?1", vec![text(task_id(&agent_id, &slug))])?.into_iter().next())
    }
}
