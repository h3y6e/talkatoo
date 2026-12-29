use serde::Serialize;
use usage_rs::Args;

use crate::{
    args::Common,
    device::{Device, Room, pages_to_read},
    dirs,
    error::Result,
    output::{Output, counted},
    position::Pending,
    store::Store,
};

/// Show how much room the Pendant has left and how much is not imported yet
///
/// Works while the Pendant records, because it reads no page.
#[derive(Args)]
#[usage(
    effect = "read",
    example("talkatoo status --json", header = "Read the numbers from a script")
)]
pub struct Status {
    #[usage(flatten)]
    pub common: Common,
}

#[derive(Serialize)]
struct Summary {
    #[serde(flatten)]
    pending: Pending,
    skipped_pages: usize,
    #[serde(flatten)]
    room: Room,
}

impl Status {
    pub fn run(self, output: &Output) -> Result<()> {
        let status = Device::connect()?.status()?;
        let store = Store::new(&self.common.data_dir()?, &dirs::state()?, &status.storage);
        let position = store.load_position()?;
        let summary = Summary {
            pending: Pending::count(position.as_ref(), status.run, status.pages()),
            skipped_pages: position.map_or(0, |position| {
                position.skipped.len() + position.unconverted.len()
            }),
            room: status.room(),
        };
        output.success(&summary)?;
        if output.json {
            return Ok(());
        }
        output.line(&format!(
            "not imported: {}",
            pages_to_read(
                summary.pending.pending_pages,
                summary.pending.pending_pages_exact
            )
        ))?;
        if summary.skipped_pages > 0 {
            output.line(&format!(
                "skipped: {} that could not be imported",
                counted(summary.skipped_pages, "page")
            ))?;
        }
        output.line(&summary.room.to_string())
    }
}
