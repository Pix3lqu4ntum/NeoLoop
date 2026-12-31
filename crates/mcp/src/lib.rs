//! MCP server over stdio, giving AI agents the modeling engine as tools.

mod files;
mod input;
mod session;
mod view;

use std::sync::{Mutex, MutexGuard};

use rmcp::{
    ServerHandler, ServiceExt,
    handler::server::wrapper::Parameters,
    model::{Implementation, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
    transport::stdio,
};

use input::{
    AddAttributeTo, CreateAssociation, CreateEntity, Delete, ExportSql, New, Open, Rename, Save,
};
use session::Session;

const INSTRUCTIONS: &str = "Merise conceptual data modeling (MCD). The server holds one model, \
    empty at start. Objects are designated by name, without regard to case. Entity, association \
    and attribute names are unique, attribute names across the whole model. Every entity needs an \
    identifier before the logical model (MLD) or the SQL can be generated. Nothing is written to \
    disk before save_model or export_sql with a path.";

#[derive(Default)]
struct Server {
    session: Mutex<Session>,
}

impl Server {
    fn session(&self) -> MutexGuard<'_, Session> {
        // The model only changes through commands, which leave it whole.
        self.session.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[tool_router]
impl Server {
    #[tool(description = "Start an empty model, without a file")]
    fn new_model(&self, Parameters(args): Parameters<New>) -> Result<String, String> {
        self.session().new_model(args)
    }

    #[tool(description = "Open a .neoloop.json file, replacing the current model")]
    fn open_model(&self, Parameters(args): Parameters<Open>) -> Result<String, String> {
        self.session().open_model(args)
    }

    #[tool(
        description = "Save the model to a .neoloop.json file. An existing file is only replaced \
                       if this server opened or wrote it and nothing else changed it since"
    )]
    fn save_model(&self, Parameters(args): Parameters<Save>) -> Result<String, String> {
        self.session().save_model(args)
    }

    #[tool(description = "Read the whole model as JSON, with the Merise warnings")]
    fn get_model(&self) -> Result<String, String> {
        self.session().get_model()
    }

    #[tool(description = "Create an entity, optionally with its attributes")]
    fn create_entity(&self, Parameters(args): Parameters<CreateEntity>) -> Result<String, String> {
        self.session().create_entity(args)
    }

    #[tool(description = "Add an attribute to an entity or an association")]
    fn add_attribute(
        &self,
        Parameters(args): Parameters<AddAttributeTo>,
    ) -> Result<String, String> {
        self.session().add_attribute(args)
    }

    #[tool(description = "Link entities with an association and its cardinalities")]
    fn add_association(
        &self,
        Parameters(args): Parameters<CreateAssociation>,
    ) -> Result<String, String> {
        self.session().add_association(args)
    }

    #[tool(description = "Rename an entity, an association or an attribute")]
    fn rename(&self, Parameters(args): Parameters<Rename>) -> Result<String, String> {
        self.session().rename(args)
    }

    #[tool(
        description = "Delete an entity (with its attributes and associations), an association or \
                       an attribute"
    )]
    fn delete(&self, Parameters(args): Parameters<Delete>) -> Result<String, String> {
        self.session().delete(args)
    }

    #[tool(description = "Place every object of the diagram so that the cards do not overlap")]
    fn auto_layout(&self) -> Result<String, String> {
        self.session().auto_layout()
    }

    #[tool(description = "Build the logical model (MLD): tables, keys and foreign keys, as JSON")]
    fn generate_mld(&self) -> Result<String, String> {
        self.session().generate_mld()
    }

    #[tool(
        description = "Generate the PostgreSQL script of the model, and write it to a .sql file \
                       if a path is given. An existing file is only replaced if this server wrote \
                       it"
    )]
    fn export_sql(&self, Parameters(args): Parameters<ExportSql>) -> Result<String, String> {
        self.session().export_sql(args)
    }
}

#[tool_handler]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("neoloop", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}

/// Serve the MCP protocol on the standard input and output until the client
/// closes the input. Nothing else may be printed there meanwhile.
pub fn serve_stdio() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()?;
    runtime.block_on(async {
        let service = Server::default().serve(stdio()).await?;
        service.waiting().await?;
        Ok(())
    })
}
