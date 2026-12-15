use crate::config::Config;
use crate::storage::Storage;
use minijinja::Environment;
use sqlx::PgPool;
use std::ops::Deref;
use std::sync::Arc;

pub struct Inner {
    pub db: PgPool,
    pub cfg: Config,
    pub tpl: Environment<'static>,
    pub storage: Storage,
}

#[derive(Clone)]
pub struct AppState(pub Arc<Inner>);

impl Deref for AppState {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}
