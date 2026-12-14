//! cc-haha's Claude-format transcripts. Never invoke Claude Code to resume
//! these sessions or borrow its subscription account.
pub mod brand;

use crate::sessions::{said, Answer, Sessions};
use crate::{Agent, Discovery, Location, Source};
use std::path::{Path, PathBuf};

static SOURCES: [Source; 1] = [Source {
    reads_as: "cc-haha",
    location: Location::named_by(&["AGENT_HUD_CC_HAHA_HOME"], "projects"),
}];

static DISCOVERY: Discovery = Discovery {
    storage: &[
        Location::home(&["AGENT_HUD_CC_HAHA_HOME"], &[".claude"], "cc-haha"),
        Location::app_data(&["com.claude-code-haha.desktop"], ""),
    ],
    commands: &["claude-haha"],
    ..Discovery::NONE
};

pub static AGENT: Agent = Agent {
    id: "cc-haha",
    name: "Claude haha",
    sessions: Some(&Sessions {
        archived: said::ARCHIVES_NONE,
        deleted: said::DELETED_WITH_ITS_FILE,
        parent: Answer::Log("the session folder containing the subagent transcript"),
        unnamed: None,
        look: None,
        holder: said::HOLDER_NOT_FOUND,
        archive: said::KEEPS_NO_ARCHIVE,
        take: said::NOT_TAKEN_OVER,
    }),
    hooks: None,
    observer: None,
    channel: None,
    program: None,
    replies: None,
    acp: None,
    turns: Some(&crate::claude::transcript::TURNS),
    items: Some(&crate::claude::transcript::ITEMS),
    sources: crate::everywhere(&SOURCES),
    discovery: &DISCOVERY,
};

/// cc-haha writes this sidecar per session, not per project. Its presence
/// distinguishes desktop sessions in the shared ~/.claude/projects tree.
/// It is evidence only: its prompt contents are never opened here.
pub fn snapshot_path(path: &Path) -> Option<PathBuf> {
    let parent = path.parent()?;
    let session = if crate::claude::transcript::uuid(path.file_stem()?.to_str()?) {
        path.with_extension("")
    } else {
        parent
            .ancestors()
            .find(|folder| {
                folder
                    .file_name()
                    .and_then(|s| s.to_str())
                    .is_some_and(crate::claude::transcript::uuid)
            })?
            .to_path_buf()
    };
    Some(session.join("prompt-snapshots.jsonl"))
}

pub fn source_for(path: &Path, source: &'static str) -> &'static str {
    if !matches!(source, "claude" | "cc-haha") {
        return source;
    }
    if snapshot_path(path).is_some_and(|file| file.is_file()) {
        "cc-haha"
    } else {
        "claude"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cc_haha_transcript_usage_is_read_without_an_account() {
        let mut log = crate::Log::new(PathBuf::from("s.jsonl"), "cc-haha");
        log.parse(&json!({"type":"assistant", "sessionId":"s",
            "timestamp":"2026-12-09T00:00:00Z", "entrypoint":"claude-desktop",
            "message":{"id":"m1", "role":"assistant", "model":"relay-model",
                "content":[{"type":"text","text":"done"}],
                "usage":{"input_tokens":100,"output_tokens":20,
                    "cache_read_input_tokens":30,"cache_creation_input_tokens":5}}}));
        assert_eq!(log.usage.input, 100);
        assert_eq!(log.usage.output, 20);
        assert_eq!(log.usage.read, 30);
        assert_eq!(log.usage.write, 5);
        assert_eq!(log.model, "relay-model");
        assert!(AGENT.replies.is_none());
        assert!(brand::BRAND.quota.is_empty());
    }

    #[test]
    fn cc_haha_snapshot_identifies_only_its_session_and_children() {
        let temp = tempfile::tempdir().unwrap();
        let session = temp.path().join("a13ae0b7-3ba4-4e35-af3f-80f8fb300c67");
        std::fs::create_dir_all(&session).unwrap();
        let path = session.with_extension("jsonl");
        assert_eq!(source_for(&path, "claude"), "claude");
        assert_eq!(source_for(&path, "cc-haha"), "claude");
        std::fs::write(session.join("prompt-snapshots.jsonl"), "").unwrap();
        assert_eq!(source_for(&path, "claude"), "cc-haha");
        assert_eq!(
            source_for(&session.join("subagents/agent-a.jsonl"), "claude"),
            "cc-haha"
        );
        assert_eq!(
            source_for(&temp.path().join("other.jsonl"), "claude"),
            "claude"
        );
        assert_eq!(source_for(&path, "codex"), "codex");
    }
}
