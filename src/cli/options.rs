//! The command-line arguments, described for `clap`.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

/// Decimal integer (with optional `_`) or hexadecimal (`0x...`).
fn count(text: &str) -> Result<u64, String> {
    let parsed = match text.strip_prefix("0x") {
        Some(hex) => u64::from_str_radix(hex, 16),
        None => text.replace('_', "").parse(),
    };
    parsed.map_err(|_| format!("`{text}` is not an integer"))
}

/// Calculator model.
#[derive(Clone, Copy, ValueEnum)]
pub enum ModelOpt {
    N0110,
    N0115,
    N0120,
}

impl ModelOpt {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::N0110 => "n0110",
            Self::N0115 => "n0115",
            Self::N0120 => "n0120",
        }
    }
}

/// Layout of the emulated firmware.
#[derive(Clone, Copy, ValueEnum)]
pub enum FirmwareOpt {
    /// Surveyed devices (Epsilon 23–24): the one that eadkp applications assume.
    #[value(name = "24")]
    V24,
    /// Official Epsilon 26.4.0.
    #[value(name = "26.4.0")]
    V26,
}

impl FirmwareOpt {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::V24 => "24",
            Self::V26 => "26.4.0",
        }
    }
}

/// Device to emulate.
#[derive(Args)]
pub struct DeviceOpts {
    /// Calculator model
    #[arg(long, value_enum, ignore_case = true, default_value = "n0110")]
    pub model: ModelOpt,
    /// Firmware layout
    #[arg(long, value_enum, default_value = "24")]
    pub firmware: FirmwareOpt,
    /// External data of the application (ROM, script...)
    #[arg(long, value_name = "FILE")]
    pub data: Option<PathBuf>,
    /// Bytes to place in flash next to the application (.nfd file, see `flash pack`)
    #[arg(long, value_name = "FILE.nfd")]
    pub flash: Option<PathBuf>,
    /// Processor frequency in MHz, which sets the virtual time (default: the model's)
    #[arg(long, value_name = "MHZ")]
    pub mhz: Option<u32>,
}

/// nwasabi-cli: emulator of NumWorks external applications (.nwa).
///
/// Exit codes: 0 success, 1 error, 2 wrong usage, 3 the application stopped on a fault, 4 the replay of a
/// recording does not give back what was recorded.
#[derive(Parser)]
#[command(name = "nwasabi-cli", version)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Runs an application and summarizes the stop, the screen and the standard output
    Run(RunArgs),
    /// Shows the OS structures read in memory (JSON)
    Inspect(InspectArgs),
    /// Shows the result of linking
    Link(LinkArgs),
    /// Handles a file system image (42 KiB buffer)
    Fs(FsArgs),
    /// Runs each application of a folder without any key and summarizes what happened
    Survey(SurveyArgs),
    /// One JSON request per line on standard input, one response per line on output
    Session(SessionArgs),
    /// Lists the key names
    Keys(KeysArgs),
    /// Builds or reads a .nfd file (bytes to place in flash)
    Flash(FlashArgs),
    /// Checks Nwasabi files (.nwa, .nmk, .nfs, .nfd, .nds, .nrp): readable, consistent, with a summary of their content
    Check(CheckArgs),
    /// Replays a .nrp recording and checks that it gives the same stops, the same number of instructions and the same screen
    Replay(ReplayArgs),
}

#[derive(Args)]
pub struct FlashArgs {
    /// JSON output
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub op: FlashOp,
}

#[derive(Subcommand)]
pub enum FlashOp {
    /// Gathers files at their address into a .nfd
    Pack {
        /// .nfd file to write
        #[arg(long, short, value_name = "FILE.nfd")]
        out: PathBuf,
        /// Firmware slot the device must run (when the segments occupy the other one)
        #[arg(long, value_name = "a|b", value_parser = ["a", "b"])]
        active_slot: Option<String>,
        /// The segments, in the form ADDRESS=FILE (for example 0x90400000=khi120ab.tar)
        #[arg(required = true, value_name = "ADDRESS=FILE")]
        segments: Vec<String>,
    },
    /// Lists the segments of a .nfd
    List {
        /// .nfd file
        file: PathBuf,
    },
}

#[derive(Args)]
pub struct RunArgs {
    /// .nwa file (optional with --nds, which can contain the application)
    #[arg(required_unless_present = "nds")]
    pub app: Option<PathBuf>,
    /// Resumes the state saved in this .nds file (model and firmware come from the file)
    #[arg(long, value_name = "FILE.nds")]
    pub nds: Option<PathBuf>,
    /// Loads the files of this .nfs file into the calculator before launching
    #[arg(long, value_name = "FILE.nfs")]
    pub nfs: Option<PathBuf>,
    /// Saves the calculator state into this .nds file after the run
    #[arg(long, value_name = "FILE.nds")]
    pub save_nds: Option<PathBuf>,
    /// Saves the calculator files into this .nfs file after the run
    #[arg(long, value_name = "FILE.nfs")]
    pub save_nfs: Option<PathBuf>,
    #[command(flatten)]
    pub device: DeviceOpts,
    /// Maximum number of instructions (default: 10 million)
    #[arg(long, value_parser = count)]
    pub instructions: Option<u64>,
    /// Stop after this number of frames
    #[arg(long, value_parser = count)]
    pub frames: Option<u64>,
    /// Key pressed before launching (repeatable; see `keys`). With --nmk, a computer key
    /// (KeyW, key:e...) is also accepted
    #[arg(long, value_name = "KEY")]
    pub press: Vec<String>,
    /// Key mapping (.nmk file) to translate the keys of --press
    #[arg(long, value_name = "FILE.nmk")]
    pub nmk: Option<PathBuf>,
    /// Saves the final screen as PNG
    #[arg(long, value_name = "FILE.png")]
    pub screenshot: Option<PathBuf>,
    /// Records what this run does (keys, execution, final screen) into this .nrp file: `replay` replays it
    /// and checks that it gives the same thing
    #[arg(long, value_name = "FILE.nrp")]
    pub record: Option<PathBuf>,
    /// JSON output
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct InspectArgs {
    /// .nwa file to install first (otherwise: empty device)
    pub app: Option<PathBuf>,
    #[command(flatten)]
    pub device: DeviceOpts,
}

#[derive(Args)]
pub struct LinkArgs {
    /// .nwa file
    pub app: PathBuf,
    #[command(flatten)]
    pub device: DeviceOpts,
    /// Adds the sections and symbols
    #[arg(long)]
    pub map: bool,
    /// Writes the linked application in ELF format (symbols, sections, DWARF): to give to GDB with `file`
    #[arg(long, value_name = "FILE.elf")]
    pub elf: Option<PathBuf>,
    /// JSON output
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct FsArgs {
    /// Image file (0xA800 bytes; created on first write)
    #[arg(long, value_name = "FILE")]
    pub image: PathBuf,
    /// JSON output
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub op: FsOp,
}

#[derive(Subcommand)]
pub enum FsOp {
    /// Lists the files
    List,
    /// Buffer usage
    Stats,
    /// Writes the content of a file (to standard output, or into --out)
    Read {
        name: String,
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    /// Creates or replaces a file
    Write {
        name: String,
        /// Content taken from this file
        #[arg(
            long,
            value_name = "FILE",
            conflicts_with = "text",
            required_unless_present = "text"
        )]
        from: Option<PathBuf>,
        /// Content given directly
        #[arg(long)]
        text: Option<String>,
    },
    /// Removes a file
    Remove { name: String },
    /// Renames a file
    Rename { from: String, to: String },
    /// Saves all the files into a .nfs file
    Export { to: PathBuf },
    /// Loads the files of a .nfs file (replaces the existing files, except with --keep)
    Import {
        from: PathBuf,
        /// Keeps the existing files (those with the same name are replaced)
        #[arg(long)]
        keep: bool,
    },
}

#[derive(Args)]
pub struct SurveyArgs {
    /// Folders (of .nwa files) or .nwa files
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,
    /// Instructions per application (default: 40 million)
    #[arg(long, value_parser = count)]
    pub instructions: Option<u64>,
    /// JSON output
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct SessionArgs {
    /// Requests on standard input (option kept for clarity)
    #[arg(long)]
    pub stdio: bool,
    /// Records the requests that change the state (keys, time, execution...) with what was observed of them, into this .nrp file
    #[arg(long, value_name = "FILE.nrp")]
    pub record: Option<PathBuf>,
}

#[derive(Args)]
pub struct CheckArgs {
    /// The files to check: the format is recognized by the extension
    #[arg(required = true, value_name = "FILE")]
    pub files: Vec<PathBuf>,
    /// JSON output
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct ReplayArgs {
    /// Recording to replay (.nrp file)
    pub recording: PathBuf,
    /// The recording's application (.nwa file)
    pub app: PathBuf,
    /// External data of the application, if the recording had any
    #[arg(long, value_name = "FILE")]
    pub data: Option<PathBuf>,
    /// Auxiliary flash data (.nfd file), if the recording had any
    #[arg(long, value_name = "FILE.nfd")]
    pub flash: Option<PathBuf>,
    /// Saves the final screen as PNG
    #[arg(long, value_name = "FILE.png")]
    pub screenshot: Option<PathBuf>,
    /// JSON output
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct KeysArgs {
    /// Shows instead the mapping of a .nmk file (completed with the default): computer keys, gestures
    #[arg(long, value_name = "FILE.nmk")]
    pub nmk: Option<PathBuf>,
    /// JSON output
    #[arg(long)]
    pub json: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn the_command_line_description_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn counts_accept_hex_and_separators() {
        assert_eq!(count("0x10"), Ok(16));
        assert_eq!(count("40_000_000"), Ok(40_000_000));
        assert!(count("x").is_err());
    }

    #[test]
    fn a_run_command_is_parsed() {
        let cli = Cli::try_parse_from([
            "nwasabi-cli",
            "run",
            "app.nwa",
            "--model",
            "n0120",
            "--firmware",
            "26.4.0",
            "--instructions",
            "1_000",
            "--press",
            "ok",
            "--press",
            "up",
            "--json",
        ])
        .unwrap();
        let Command::Run(run) = cli.command else {
            panic!("run expected");
        };
        assert_eq!(run.device.model.as_str(), "n0120");
        assert_eq!(run.device.firmware.as_str(), "26.4.0");
        assert_eq!(run.instructions, Some(1000));
        assert_eq!(run.press, ["ok", "up"]);
        assert!(run.json);
    }

    #[test]
    fn mistakes_are_refused() {
        assert!(Cli::try_parse_from(["nwasabi-cli", "run"]).is_err());
        assert!(Cli::try_parse_from(["nwasabi-cli", "run", "a.nwa", "--model", "n9999"]).is_err());
        assert!(Cli::try_parse_from(["nwasabi-cli", "fs", "list"]).is_err());
        assert!(
            Cli::try_parse_from(["nwasabi-cli", "fs", "--image", "i", "write", "a.py"]).is_err()
        );
    }
}
