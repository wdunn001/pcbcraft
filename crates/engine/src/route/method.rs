//! The seam between `route.auto` and the routing methods behind it.
//!
//! A method plans copper from a read only view of the project. The driver here
//! applies the plan and refuses it when it adds a design rule error, so no method
//! can skip that gate. See `docs/design/topological-routing.md`.
//!
//! # Dependencies
//! - crates/engine/src/route_auto.rs
//! - crates/engine/src/route/mod.rs

use crate::Error;
use crate::route_auto::{RouteInput, RunOutcome, Walkaround, first_new_error};
use pcbcraft_doc::{Id, Project, Track, Via};
use std::collections::BTreeSet;

/// Design rule errors on a board, as `crate::route::errors` lists them.
pub(crate) type BoardErrors = BTreeSet<(&'static str, Vec<Id>)>;

/// Everything a method may read while planning.
pub(crate) struct RouteJob<'a> {
    /// The design before routing.
    pub project: &'a Project,
    /// First object id the plan may use.
    pub next_id: Id,
    /// Errors the board already had.
    pub errors_before: &'a BoardErrors,
    /// Connections, layer and limits to route with.
    pub input: &'a RouteInput<'a>,
}

/// The copper a method proposes: the whole track and via lists after routing.
pub(crate) struct RoutePlan {
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    /// First object id still free after the plan.
    pub next_id: Id,
    pub outcome: RunOutcome,
}

/// One way of routing open connections.
///
/// # Rules
/// - Plans only. It never changes the project it is given.
/// - Identical input and seed give an identical plan.
/// - Limits are iteration counts, never time.
///
/// # Implementations
/// - crates/engine/src/route_auto.rs
pub(crate) trait RouteMethod {
    /// Name used in the `method` parameter and in the report.
    fn id(&self) -> &'static str;
    /// Propose copper for the job.
    fn plan(&self, job: &RouteJob<'_>) -> Result<RoutePlan, Error>;
}

/// The method a `method` parameter names; walkaround when it names none.
pub(crate) fn method(name: Option<&str>) -> Result<&'static dyn RouteMethod, Error> {
    match name {
        None | Some("walkaround") => Ok(&Walkaround),
        Some("topological") => Err(Error::Invalid(
            "route.auto: the topological method is not built yet; use walkaround".into(),
        )),
        Some(_) => Err(Error::Invalid(
            "route.auto: unknown method; use walkaround".into(),
        )),
    }
}

/// Plan with `method` and commit the copper only when it adds no design rule error.
pub(crate) fn drive(
    method: &dyn RouteMethod,
    p: &mut Project,
    next: &mut Id,
    input: &RouteInput<'_>,
) -> Result<RunOutcome, Error> {
    let before = crate::route::errors(p);
    let plan = method.plan(&RouteJob {
        project: p,
        next_id: *next,
        errors_before: &before,
        input,
    })?;
    let tracks = std::mem::replace(&mut p.board.tracks, plan.tracks);
    let vias = std::mem::replace(&mut p.board.vias, plan.vias);
    if let Some(code) = first_new_error(&before, &crate::route::errors(p)) {
        p.board.tracks = tracks;
        p.board.vias = vias;
        return Err(Error::Invalid(format!(
            "route.auto would break the {code} check; nothing was changed",
        )));
    }
    *next = plan.next_id;
    Ok(plan.outcome)
}
