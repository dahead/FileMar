//! [`Host`]'s jobs of API 0.9: work the plugin starts itself, and the file operations it asks filemar for – one
//! function per operation, each a job.

use super::{Error, FileOperation, Host, OperationOptions, check, strs};
use crate::abi::{
    self, FmCompress, FmCopyAs, FmCreate, FmExtract, FmJobStart, FmLink, FmOperationFn, FmOperationOptions, FmRemove,
    FmRename, FmRestore, FmSetAttributes, FmStr, FmStrList, FmTransfer,
};

/// How filemar shows work the plugin starts ([`Host::job_start`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JobShow {
    /// The user can cancel it: [`crate::Event::JobCancelled`] follows.
    pub cancellable: bool,
    /// A slim bar in the status bar of every window instead of a card.
    pub status_bar: bool,
}

impl Host {
    /// Starts work of the plugin's own as a job and shows it under `title`. Report with [`Host::job_progress`]
    /// and end it with [`Host::job_end`], also when the user cancelled it.
    pub fn job_start(&self, title: &str, show: JobShow) -> Result<u64, Error> {
        let flags = if show.cancellable { abi::JOB_CANCELLABLE } else { 0 }
            | if show.status_bar { abi::JOB_STATUS_BAR } else { 0 };
        let raw = FmJobStart { size: size_of::<FmJobStart>(), title: FmStr::new(title), flags };
        let mut job = 0;
        // SAFETY: valid table; `raw`, its string and `job` live for the call.
        check(unsafe { (self.api.job_start)(self.api.host, &raw, &mut job) })?;
        Ok(job)
    }

    /// The work started with [`Host::job_start`] is over: its card goes.
    pub fn job_end(&self, job: u64) -> Result<(), Error> {
        // SAFETY: valid table.
        check(unsafe { (self.api.job_end)(self.api.host, job) })
    }

    /// Cancels a file operation the plugin asked for ([`Host::operation`]); its [`crate::Event::JobEnded`]
    /// follows. Blocks until filemar answered.
    pub fn job_cancel(&self, job: u64) -> Result<(), Error> {
        // SAFETY: valid table.
        check(unsafe { (self.api.job_cancel)(self.api.host, job) })
    }

    /// Runs a file operation with filemar's engine (its card, conflicts, undo) and returns the number of its job:
    /// [`crate::Event::JobEnded`] tells the result, [`crate::Event::JobProgress`] the progress (when subscribed),
    /// [`Host::job_cancel`] cancels it.
    pub fn operation(&self, operation: &FileOperation<'_>, options: &OperationOptions<'_>) -> Result<u64, Error> {
        let options = FmOperationOptions {
            size: size_of::<FmOperationOptions>(),
            conflict: options.conflict as u32,
            flags: if options.select { abi::OPF_SELECT } else { 0 },
            list: options.list.raw(),
        };
        let api = &self.api;
        let list = |items: &[FmStr]| FmStrList::new(items);
        match *operation {
            FileOperation::Copy { sources, target } | FileOperation::Move { sources, target } => {
                let sources = strs(sources);
                let raw =
                    FmTransfer { size: size_of::<FmTransfer>(), sources: list(&sources), folder: FmStr::new(target) };
                let run = if matches!(operation, FileOperation::Copy { .. }) { api.op_copy } else { api.op_move };
                self.run(run, &raw, &options)
            }
            FileOperation::CopyAs { pairs } => {
                let (sources, targets) = (firsts(pairs), seconds(pairs));
                let raw = FmCopyAs { size: size_of::<FmCopyAs>(), sources: list(&sources), targets: list(&targets) };
                self.run(api.op_copy_as, &raw, &options)
            }
            FileOperation::Rename { source, name } => self.rename(&[(source, name)], &options),
            FileOperation::RenameMany { pairs } => self.rename(pairs, &options),
            FileOperation::Trash { sources } | FileOperation::Delete { sources } => {
                let sources = strs(sources);
                let raw = FmRemove { size: size_of::<FmRemove>(), sources: list(&sources) };
                let run = if matches!(operation, FileOperation::Trash { .. }) { api.op_trash } else { api.op_delete };
                self.run(run, &raw, &options)
            }
            FileOperation::Compress { sources, archive, format, level } => {
                let sources = strs(sources);
                let raw = FmCompress {
                    size: size_of::<FmCompress>(),
                    sources: list(&sources),
                    archive: FmStr::new(archive),
                    format: format as u32,
                    level: level.unwrap_or(abi::ARCHIVE_LEVEL_DEFAULT),
                };
                self.run(api.op_compress, &raw, &options)
            }
            FileOperation::Extract { archives, target } => {
                let archives = strs(archives);
                let raw =
                    FmExtract { size: size_of::<FmExtract>(), archives: list(&archives), folder: FmStr::new(target) };
                self.run(api.op_extract, &raw, &options)
            }
            FileOperation::NewFolder { path } | FileOperation::NewFile { path } => {
                let raw = FmCreate { size: size_of::<FmCreate>(), path: FmStr::new(path) };
                let folder = matches!(operation, FileOperation::NewFolder { .. });
                self.run(if folder { api.op_new_folder } else { api.op_new_file }, &raw, &options)
            }
            FileOperation::Link { sources, target, names } | FileOperation::Symlink { sources, target, names } => {
                let (sources, names) = (strs(sources), strs(names));
                let raw = FmLink {
                    size: size_of::<FmLink>(),
                    sources: list(&sources),
                    folder: FmStr::new(target),
                    names: list(&names),
                };
                let run = if matches!(operation, FileOperation::Link { .. }) { api.op_link } else { api.op_symlink };
                self.run(run, &raw, &options)
            }
            FileOperation::Restore { items } => {
                let items: Vec<FmStr> = items.iter().map(|i| FmStr::new(&i.0)).collect();
                let raw = FmRestore { size: size_of::<FmRestore>(), items: list(&items) };
                self.run(api.op_restore, &raw, &options)
            }
            FileOperation::EmptyTrash => {
                let mut job = 0;
                // SAFETY: valid table; the options and `job` live for the call.
                check(unsafe { (api.op_empty_trash)(api.host, &options, &mut job) }).map(|()| job)
            }
            FileOperation::SetAttributes { sources, attributes } => {
                let sources = strs(sources);
                let raw = FmSetAttributes {
                    size: size_of::<FmSetAttributes>(),
                    sources: list(&sources),
                    attributes: attributes.raw(),
                };
                self.run(api.op_set_attributes, &raw, &options)
            }
        }
    }

    fn rename(&self, pairs: &[(&str, &str)], options: &FmOperationOptions) -> Result<u64, Error> {
        let (sources, names) = (firsts(pairs), seconds(pairs));
        let raw =
            FmRename { size: size_of::<FmRename>(), sources: FmStrList::new(&sources), names: FmStrList::new(&names) };
        self.run(self.api.op_rename, &raw, options)
    }

    /// Calls one operation's function and returns the number of its job.
    fn run<T>(&self, run: FmOperationFn<T>, operation: &T, options: &FmOperationOptions) -> Result<u64, Error> {
        let mut job = 0;
        // SAFETY: valid table; the operation's struct, everything it points to, the options and `job` live for
        // the call (the callers keep the lists alive).
        check(unsafe { run(self.api.host, operation, options, &mut job) }).map(|()| job)
    }
}

fn firsts(pairs: &[(&str, &str)]) -> Vec<FmStr> {
    pairs.iter().map(|p| FmStr::new(p.0)).collect()
}

fn seconds(pairs: &[(&str, &str)]) -> Vec<FmStr> {
    pairs.iter().map(|p| FmStr::new(p.1)).collect()
}
