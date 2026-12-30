//! The Claude accounts used side by side on this computer.
//!
//! Claude Code keeps everything about one sign-in — credentials, settings and session logs —
//! in one configuration directory, so an account here *is* that directory: `~/.claude` for
//! the default account, and `~/.claude-work` for the one its name calls `work`. Nothing
//! about the account itself is read to tell them apart.

use std::{
    collections::BTreeSet,
    env,
    path::{Path, PathBuf},
    sync::Mutex,
};

const DIRECTORY: &str = ".claude";
/// Claude Code keeps this file inside a configuration directory it was pointed at, which is
/// what tells an account from a folder that is only named like one. It is never opened.
const ACCOUNT_FILE: &str = ".claude.json";
const DEFAULT_KEY: &str = "claude";
const MAX_SLUG_LEN: usize = 32;

/// One Claude account, held as its provider key: `claude`, or `claude:work`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Account(&'static str);

impl Account {
    pub const DEFAULT: Account = Account(DEFAULT_KEY);

    /// The account a provider key names, or `None` for a key no account can have. Keys arrive
    /// from another computer's file as well as from this one's directories.
    pub fn parse(key: &str) -> Option<Self> {
        if key == DEFAULT_KEY {
            return Some(Self::DEFAULT);
        }
        let slug = key.strip_prefix(DEFAULT_KEY)?.strip_prefix(':')?;
        let valid = (1..=MAX_SLUG_LEN).contains(&slug.len())
            && slug.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
            });
        valid.then(|| Self(interned(key)))
    }

    pub fn key(self) -> &'static str {
        self.0
    }

    /// The part of the directory's name that names the account; `None` for the default one.
    fn slug(self) -> Option<&'static str> {
        self.0.strip_prefix(DEFAULT_KEY)?.strip_prefix(':')
    }

    /// What the account is called until the user names it.
    pub fn default_name(self) -> String {
        let Some(slug) = self.slug() else { return "Personal".to_string() };
        let (first, rest) = slug.split_at(1);
        format!("{}{rest}", first.to_ascii_uppercase())
    }

    /// The file QuotaStation keeps something about this account in.
    pub fn file_name(self, stem: &str) -> String {
        match self.slug() {
            Some(slug) => format!("{stem}.{slug}.json"),
            None => format!("{stem}.json"),
        }
    }

    /// The directory Claude Code keeps this account's configuration, credentials, and session
    /// logs in.
    ///
    /// `CLAUDE_CONFIG_DIR` may list several directories for the default account; everything
    /// but the logs is read from the first one. One that belongs to a named account says
    /// where this process was started from, not where the default account lives.
    pub fn home(self) -> Option<PathBuf> {
        match self.slug() {
            Some(slug) => Some(user_home()?.join(format!("{DIRECTORY}-{slug}"))),
            None => configured_home()
                .filter(|home| account_of(home) == Self::DEFAULT)
                .or_else(|| Some(user_home()?.join(DIRECTORY))),
        }
    }

    /// Every directory holding this account's session logs. Discovery fails when
    /// `CLAUDE_CONFIG_DIR` names only directories without logs, which says nothing about the
    /// default account's own directory.
    pub fn log_homes(self) -> Vec<PathBuf> {
        if self != Self::DEFAULT {
            return self.home().into_iter().collect();
        }
        let mut homes = ccusage_adapter_claude::claude_paths().unwrap_or_default();
        homes.retain(|home| account_of(home) == Self::DEFAULT);
        if homes.is_empty() {
            homes.extend(self.home());
        }
        homes
    }
}

/// Keys live as long as the process, which is what lets a provider be copied like the plain
/// identifier it is. There is one per account, so what this keeps is bounded by them.
fn interned(key: &str) -> &'static str {
    static KEYS: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut keys = KEYS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(&known) = keys.get(key) {
        return known;
    }
    let key: &'static str = key.to_string().leak();
    keys.insert(key);
    key
}

fn user_home() -> Option<PathBuf> {
    env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")).map(PathBuf::from)
}

/// The first directory `CLAUDE_CONFIG_DIR` names.
fn configured_home() -> Option<PathBuf> {
    let configured = env::var_os("CLAUDE_CONFIG_DIR")?;
    let configured = configured.to_string_lossy();
    configured.split(',').map(str::trim).find(|value| !value.is_empty()).map(PathBuf::from)
}

/// Every account on this computer, the default one first.
pub fn all() -> Vec<Account> {
    std::iter::once(Account::DEFAULT).chain(named()).collect()
}

/// The accounts with a directory of their own beside the default one.
pub fn named() -> Vec<Account> {
    user_home().map(|home| named_in(&home)).unwrap_or_default()
}

fn named_in(home: &Path) -> Vec<Account> {
    let Ok(entries) = std::fs::read_dir(home) else { return Vec::new() };
    let mut accounts: Vec<Account> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let slug = name.strip_prefix(DIRECTORY)?.strip_prefix('-')?.to_ascii_lowercase();
            let account = Account::parse(&format!("{DEFAULT_KEY}:{slug}"))?;
            entry.path().join(ACCOUNT_FILE).is_file().then_some(account)
        })
        .collect();
    accounts.sort();
    accounts
}

/// The account a configuration directory belongs to. Any directory that is not a named
/// account's is the default account's, wherever it is.
fn account_of(directory: &Path) -> Account {
    let Ok(directory) = std::fs::canonicalize(directory) else { return Account::DEFAULT };
    named()
        .into_iter()
        .find(|account| {
            account.home().and_then(|home| std::fs::canonicalize(home).ok()).as_ref()
                == Some(&directory)
        })
        .unwrap_or(Account::DEFAULT)
}

/// The account of the Claude Code that started this process, which hands its own
/// `CLAUDE_CONFIG_DIR` to the status line and the hooks it runs.
pub fn current() -> Account {
    configured_home().map_or(Account::DEFAULT, |home| account_of(&home))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_is_a_directory_claude_code_has_signed_in_from() {
        let home = env::temp_dir().join(format!("quotastation-accounts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for name in [".claude", ".claude-work", ".claude-Side", ".claude-a b", ".claudette"] {
            std::fs::create_dir_all(home.join(name)).expect("create directory");
            std::fs::write(home.join(name).join(ACCOUNT_FILE), "{}").expect("write file");
        }
        std::fs::create_dir_all(home.join(".claude-backup")).expect("create directory");

        let keys: Vec<_> = named_in(&home).into_iter().map(Account::key).collect();
        let _ = std::fs::remove_dir_all(&home);
        assert_eq!(keys, ["claude:side", "claude:work"]);
    }

    #[test]
    fn a_key_from_another_computer_names_an_account_or_nothing() {
        assert_eq!(Account::parse("claude"), Some(Account::DEFAULT));
        let work = Account::parse("claude:work").expect("an account");
        assert_eq!(work.default_name(), "Work");
        assert_eq!(work.file_name("readings"), "readings.work.json");
        for key in ["claude:", "claude:../x", "claude:Work", "claudework", "codex"] {
            assert_eq!(Account::parse(key), None, "{key}");
        }
    }
}
