//! Late-join resync commands: replay relay ops from a stored sequence or apply a peer snapshot.
//!
//! # Rules
//! - Replay refuses when the stored `collab_seq` falls before the relay log window.
//! - Peer snapshots replace the session project, revision and next id together.
//! - `collab_seq` is recorded only while `in_room` is true.
//!
//! # Dependencies
//! - crates/engine/src/collab/apply.rs
//! - crates/engine/src/collab/mod.rs
//! - crates/engine/src/lib.rs (`Session`)

use super::{
    CollabSnapshot, OrderedRoomApply, ResyncStrategy, RoomOp, apply_room_command, resync_strategy,
};
use crate::{CommandSpec, Error, Session};
use serde::Deserialize;
use serde_json::{Value, json};

const MAX_REPLAY_OPS: usize = 2048;

/// True when `id` is a late-join or room metadata command handled here.
pub fn handles(command: &str) -> bool {
    matches!(
        command,
        "room.collab_seq" | "room.late_join_replay" | "room.late_join_snapshot"
    )
}

pub(super) fn commands() -> Vec<CommandSpec> {
    let op_item = json!({
        "type":"object",
        "properties":{
            "seq":{"type":"integer","minimum":1},
            "command":{"type":"string","minLength":1,"maxLength":128},
            "params":{"type":"object"},
            "local":{"type":["integer","null"]}
        },
        "required":["seq","command","params"],
        "additionalProperties":false
    });
    vec![
        CommandSpec {
            id: "room.collab_seq",
            description: "Record the relay sequence number this cloud save reflects, or clear it when leaving a room",
            input_schema: crate::schema(
                json!({
                    "seq":{"type":"integer","minimum":0},
                    "in_room":{"type":"boolean"}
                }),
                &["in_room"],
            ),
        },
        CommandSpec {
            id: "room.late_join_replay",
            description: "Catch a late joiner up by replaying relay ops after the stored collab_seq when the log still reaches back",
            input_schema: crate::schema(
                json!({
                    "log_start_seq":{"type":"integer","minimum":1},
                    "ops":{"type":"array","maxItems":MAX_REPLAY_OPS,"items":op_item}
                }),
                &["log_start_seq", "ops"],
            ),
        },
        CommandSpec {
            id: "room.late_join_snapshot",
            description: "Replace the joiner session from an encoded peer snapshot when the relay log no longer reaches the stored collab_seq",
            input_schema: crate::schema(
                json!({
                    "revision":{"type":"integer","minimum":0},
                    "next_id":{"type":"integer","minimum":1},
                    "project":{"type":"object"}
                }),
                &["revision", "next_id", "project"],
            ),
        },
    ]
}

/// Run a room join or metadata command against the live session.
pub fn run(session: &mut Session, command: &str, params: &Value) -> Result<Value, Error> {
    match command {
        "room.collab_seq" => run_collab_seq(session, params),
        "room.late_join_replay" => run_late_join_replay(session, params),
        "room.late_join_snapshot" => run_late_join_snapshot(session, params),
        _ => Err(Error::Invalid(format!("unknown room command: {command}"))),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CollabSeqParams {
    #[serde(default)]
    seq: u64,
    in_room: bool,
}

fn run_collab_seq(session: &mut Session, params: &Value) -> Result<Value, Error> {
    let p: CollabSeqParams = crate::parse(params)?;
    super::update_collab_seq_in_room(session, p.seq, p.in_room);
    Ok(json!({"collab_seq": session.project.collab_seq}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplayParams {
    log_start_seq: u64,
    ops: Vec<RoomOpParams>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RoomOpParams {
    seq: u64,
    #[serde(default)]
    local: Option<u64>,
    command: String,
    params: Value,
}

impl From<RoomOpParams> for RoomOp {
    fn from(v: RoomOpParams) -> RoomOp {
        RoomOp {
            seq: v.seq,
            local: v.local,
            command: v.command,
            params: v.params,
        }
    }
}

fn run_late_join_replay(session: &mut Session, params: &Value) -> Result<Value, Error> {
    let p: ReplayParams = crate::parse(params)?;
    if p.log_start_seq == 0 {
        return Err(Error::Invalid("log_start_seq must be at least 1".into()));
    }
    if p.ops.len() > MAX_REPLAY_OPS {
        return Err(Error::Invalid(format!(
            "at most {MAX_REPLAY_OPS} replay ops are allowed"
        )));
    }
    let stored = session.project.collab_seq;
    let from_seq = match resync_strategy(stored, p.log_start_seq) {
        ResyncStrategy::ReplayFromLog(seq) => seq,
        ResyncStrategy::PeerSnapshot => {
            return Err(Error::Invalid(
                "relay log no longer reaches the stored collab_seq; request a peer snapshot".into(),
            ));
        }
    };
    let applied = replay_ops_after(
        session,
        from_seq,
        p.ops.into_iter().map(Into::into).collect(),
    )?;
    if applied > from_seq {
        super::update_collab_seq_in_room(session, applied, true);
    }
    Ok(json!({"applied": applied, "from_seq": from_seq}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SnapshotParams {
    revision: u64,
    next_id: u64,
    project: pcbcraft_doc::Project,
}

fn run_late_join_snapshot(session: &mut Session, params: &Value) -> Result<Value, Error> {
    let p: SnapshotParams = crate::parse(params)?;
    p.project.validate().map_err(Error::Invalid)?;
    let bytes = serde_json::to_vec(&p.project).map_err(|e| Error::Invalid(e.to_string()))?;
    let snap = CollabSnapshot {
        revision: p.revision,
        next_id: p.next_id,
        project: bytes,
    };
    apply_peer_snapshot(session, &snap)?;
    Ok(json!({"revision": session.revision, "next_id": session.collab_next_id()}))
}

/// Replay relay ops with sequence numbers strictly greater than `from_seq`.
pub fn replay_ops_after(
    session: &mut Session,
    from_seq: u64,
    ops: Vec<RoomOp>,
) -> Result<u64, Error> {
    let mut order = OrderedRoomApply::new(from_seq);
    for op in ops {
        if op.seq <= from_seq {
            continue;
        }
        for ready in order.ingest(op) {
            apply_room_command(session, &ready.command, ready.params.clone())?;
        }
    }
    Ok(order.applied())
}

/// Replace the joiner from a peer-encoded snapshot.
pub fn apply_peer_snapshot(session: &mut Session, peer: &CollabSnapshot) -> Result<(), Error> {
    let project: pcbcraft_doc::Project =
        serde_json::from_slice(&peer.project).map_err(|e| Error::Invalid(e.to_string()))?;
    project.validate().map_err(Error::Invalid)?;
    session.apply_collab_state(project, peer.revision, peer.next_id);
    Ok(())
}

/// Encode the current session for sending to a late joiner.
pub fn encode_peer_snapshot(session: &Session) -> Result<CollabSnapshot, Error> {
    CollabSnapshot::from_session(session)
}

#[cfg(test)]
mod tests {
    use super::super::{ResyncStrategy, apply_room_command, update_collab_seq_in_room};
    use super::*;
    use serde_json::json;

    fn ops_through(seq: u64) -> Vec<RoomOp> {
        let mut out = Vec::new();
        if seq >= 1 {
            out.push(RoomOp {
                seq: 1,
                local: None,
                command: "net.create".into(),
                params: json!({"name":"ROOM"}),
            });
        }
        if seq >= 2 {
            out.push(RoomOp {
                seq: 2,
                local: None,
                command: "component.add".into(),
                params: json!({"kind":"resistor","reference":"R9","position":{"x":80,"y":40}}),
            });
        }
        if seq >= 3 {
            out.push(RoomOp {
                seq: 3,
                local: None,
                command: "net.create".into(),
                params: json!({"name":"LATE_NET"}),
            });
        }
        out
    }

    fn apply_through(session: &mut Session, seq: u64) -> Result<(), Error> {
        let mut order = OrderedRoomApply::new(0);
        for op in ops_through(seq) {
            for ready in order.ingest(op) {
                apply_room_command(session, &ready.command, ready.params.clone())?;
            }
        }
        update_collab_seq_in_room(session, seq, true);
        Ok(())
    }

    #[test]
    fn a_late_joiner_resyncs_from_the_stored_sequence() -> Result<(), Error> {
        let mut alice = Session::sample()?;
        apply_through(&mut alice, 3)?;
        let peer_snap = CollabSnapshot::from_session(&alice)?;

        let mut carol = Session::sample()?;
        apply_through(&mut carol, 1)?;
        carol.project.collab_seq = Some(1);

        replay_ops_after(&mut carol, 1, ops_through(3))?;
        update_collab_seq_in_room(&mut carol, 3, true);

        assert_eq!(
            CollabSnapshot::from_session(&carol)?,
            peer_snap,
            "replay should reach the same project as the peers"
        );
        assert_eq!(
            resync_strategy(Some(1), 1),
            ResyncStrategy::ReplayFromLog(1)
        );
        Ok(())
    }

    #[test]
    fn a_late_joiner_gets_a_peer_snapshot_when_the_log_no_longer_reaches_back() -> Result<(), Error>
    {
        let mut alice = Session::sample()?;
        apply_through(&mut alice, 2)?;
        let peer_snap = encode_peer_snapshot(&alice)?;

        let mut carol = Session::sample()?;
        carol.project.collab_seq = Some(1);
        assert_eq!(
            resync_strategy(Some(1), 50),
            ResyncStrategy::PeerSnapshot,
            "stale seq should request a snapshot"
        );

        apply_peer_snapshot(&mut carol, &peer_snap)?;
        assert_eq!(
            CollabSnapshot::from_session(&carol)?,
            peer_snap,
            "peer snapshot should match the room"
        );
        Ok(())
    }
}
