use super::setting_writes::*;
use super::*;

struct SetupFolders {
    base: tempfile::TempDir,
    inbox: PathBuf,
    archive: PathBuf,
    target: PathBuf,
}

mod columns;
mod continuous;
mod loading_and_filing;
mod mail_sorting;
mod open_rules;
mod paths_and_servers;
mod sorting;
mod writing;

use self::loading_and_filing::*;
use self::paths_and_servers::*;
