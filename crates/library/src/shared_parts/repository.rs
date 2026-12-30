//! The address of a shared library: a git repository on a host whose files are read over https.
//!
//! # Dependencies
//! - crates/library/src/shared_parts.rs

/// A repository and branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    host: Host,
    /// `owner/name`, with groups on hosts that have them.
    project: String,
    branch: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Host {
    GitHub,
    GitLab,
}

impl Repository {
    /// Read an address as copied from the browser or used with `git clone`, with an optional
    /// `/tree/branch` at its end.
    pub fn parse(address: &str) -> Option<Self> {
        let (host, rest) = address.trim().strip_prefix("https://")?.split_once('/')?;
        let host = match host {
            "github.com" => Host::GitHub,
            "gitlab.com" => Host::GitLab,
            _ => return None,
        };
        let rest = rest.trim_end_matches('/');
        let (project, branch) = rest
            .split_once("/-/tree/")
            .or_else(|| rest.split_once("/tree/"))
            .unwrap_or((rest, "main"));
        let project = project.strip_suffix(".git").unwrap_or(project);
        let word = |w: &str| {
            !w.is_empty()
                && !w.starts_with('.')
                && w.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        };
        let depth = project.split('/').count();
        let depth_fits = match host {
            Host::GitHub => depth == 2,
            Host::GitLab => (2..=6).contains(&depth),
        };
        (depth_fits && project.split('/').all(word) && branch.split('/').all(word)).then(|| Self {
            host,
            project: project.to_owned(),
            branch: branch.to_owned(),
        })
    }

    /// The name shown to the person: `owner/name`.
    pub fn name(&self) -> &str {
        &self.project
    }

    /// The address as it is kept in the settings.
    pub fn address(&self) -> String {
        let (host, tree) = match self.host {
            Host::GitHub => ("github.com", "tree"),
            Host::GitLab => ("gitlab.com", "-/tree"),
        };
        match self.branch.as_str() {
            "main" => format!("https://{host}/{}", self.project),
            branch => format!("https://{host}/{}/{tree}/{branch}", self.project),
        }
    }

    pub(super) fn file_url(&self, path: &str) -> String {
        match self.host {
            Host::GitHub => format!(
                "https://raw.githubusercontent.com/{}/{}/{path}",
                self.project, self.branch
            ),
            Host::GitLab => format!(
                "https://gitlab.com/api/v4/projects/{}/repository/files/{}/raw?ref={}",
                self.project.replace('/', "%2F"),
                path.replace('/', "%2F"),
                self.branch.replace('/', "%2F")
            ),
        }
    }

    pub(super) fn cache_key(&self) -> String {
        self.address()
            .trim_start_matches("https://")
            .replace('/', "-")
    }
}
