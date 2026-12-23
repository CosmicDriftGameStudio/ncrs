//! What the rules of the targets and the disk say about one file, whether it
//! lies in a source or hangs on a mail.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use ncrs_index::{ContentHash, Rule, RuleId, TargetId};
use ncrs_intake::{decide, hash_path, Place, SortTarget, Subject, Words};

use super::access::SortingAccess;
use super::error::SortError;
use super::{RowState, Taken};
use crate::execute::is_respelling;
use crate::rules_work::{with_candidate, RuleTry};

/// A rule that is not stored, planned as one of the target.
pub type Candidate<'a> = (&'a TargetId, &'a RuleTry);

pub struct Decider {
    /// The folder of the source; empty for mails.
    pub root: PathBuf,
    /// The run moves the files of the source.
    pub moves: bool,
    pub wanted: Vec<TargetId>,
    pub targets: Vec<(SortTarget, Vec<Rule>)>,
    pub words: Words,
}

impl Decider {
    /// With the id the candidate has in the plan, when the source files into
    /// its target.
    pub fn new(
        access: &SortingAccess,
        (root, moves): (PathBuf, bool),
        wanted: &[TargetId],
        candidate: Option<Candidate<'_>>,
    ) -> Result<(Self, Option<RuleId>), SortError> {
        let (mut targets, words) = access.with_index(|index| {
            let targets = wanted
                .iter()
                .filter_map(|id| access.target(id))
                .map(|target| {
                    let rules = index.rules_of(&target.id)?;
                    Ok((target, rules))
                })
                .collect::<Result<Vec<_>, SortError>>()?;
            Ok((targets, access.words(index)?))
        })?;
        let candidate_id = candidate.and_then(|(id, tried)| {
            let (_, rules) = targets.iter_mut().find(|(target, _)| target.id == *id)?;
            Some(with_candidate(rules, id, tried))
        });
        let decider = Self {
            root,
            moves,
            wanted: wanted.to_vec(),
            targets,
            words,
        };
        Ok((decider, candidate_id))
    }

    /// The state of the file and whether its place is held by a file that may
    /// be about to make room in the same run. `own` is where the file lies now.
    pub fn state(
        &self,
        subject: &Subject<'_>,
        own: Option<&Path>,
        hash: ContentHash,
    ) -> (RowState, bool) {
        let rules = self
            .targets
            .iter()
            .map(|(target, rules)| (target, rules.as_slice()));
        match decide(subject, &self.root, &self.wanted, rules, &self.words) {
            RowState::Place(place) => self.on_disk(vec![place], own, hash),
            RowState::Several(places) => self.on_disk(places, own, hash),
            other => (other, false),
        }
    }

    /// One taken place leaves the whole file to the user, as a run would only
    /// half file it.
    fn on_disk(
        &self,
        places: Vec<Place>,
        own: Option<&Path>,
        hash: ContentHash,
    ) -> (RowState, bool) {
        let is_single = places.len() == 1;
        let mut there = None;
        let mut open = Vec::new();
        for place in places {
            let Some(to) = self.absolute(&place) else {
                continue;
            };
            match spot(own, &to, hash) {
                Spot::Free => open.push(place),
                Spot::Same => {
                    there = Some(RowState::AlreadyThere {
                        target: place.target,
                        path: to,
                    });
                }
                Spot::Other if is_single && self.renames_within(&place.target) => {
                    return (RowState::Place(place), true);
                }
                Spot::Other => {
                    let by = Taken::OnDisk;
                    return (RowState::NameTaken { place, by }, false);
                }
            }
        }
        let state = match open.len() {
            0 => there.unwrap_or(RowState::NoRule),
            1 => RowState::Place(open.remove(0)),
            _ => RowState::Several(open),
        };
        (state, false)
    }

    pub fn target_path(&self, id: &TargetId) -> Option<&Path> {
        self.targets
            .iter()
            .find(|(target, _)| target.id == *id)
            .map(|(target, _)| target.path.as_path())
    }

    pub fn absolute(&self, place: &Place) -> Option<PathBuf> {
        Some(self.target_path(&place.target)?.join(&place.relative))
    }

    /// The run moves the files of this source around inside the target.
    fn renames_within(&self, target: &TargetId) -> bool {
        self.moves
            && self
                .target_path(target)
                .is_some_and(|folder| self.root.starts_with(folder))
    }

    /// The first row gets a name two want. With a hash, the same bytes under
    /// the same name are filed once.
    pub fn settle_names<'r>(
        &self,
        rows: impl Iterator<Item = (&'r mut RowState, Option<ContentHash>)>,
    ) {
        // Case is folded on every system: a name that differs only in case is
        // left to the user on Linux too. The Unicode form is caught on the disk.
        let mut taken: HashMap<String, Option<ContentHash>> = HashMap::new();
        for (state, hash) in rows {
            let keyed: Vec<(&Place, PathBuf, String)> = places_of(state)
                .iter()
                .filter_map(|place| {
                    let to = self.absolute(place)?;
                    let key = to.to_string_lossy().to_lowercase();
                    Some((place, to, key))
                })
                .collect();
            let clash = keyed
                .iter()
                .find_map(|(place, to, key)| Some((*place, to, *taken.get(key)?)));
            let lost = match clash {
                None => {
                    taken.extend(keyed.into_iter().map(|(_, _, key)| (key, hash)));
                    continue;
                }
                Some((place, to, held)) if held.is_some() && held == hash => {
                    RowState::AlreadyThere {
                        target: place.target.clone(),
                        path: to.clone(),
                    }
                }
                Some((place, ..)) => RowState::NameTaken {
                    place: place.clone(),
                    by: Taken::InPlan,
                },
            };
            *state = lost;
        }
    }
}

/// The free places a row is to be filed to.
pub fn places_of(state: &RowState) -> &[Place] {
    match state {
        RowState::Place(place) => std::slice::from_ref(place),
        RowState::Several(places) => places,
        _ => &[],
    }
}

/// What lies at the place a file would go to.
enum Spot {
    Free,
    /// The file itself, or another file with the same content.
    Same,
    Other,
}

fn spot(own: Option<&Path>, to: &Path, hash: ContentHash) -> Spot {
    match std::fs::symlink_metadata(to) {
        // Anything else than "not there" cannot be told free.
        Err(err) if err.kind() == io::ErrorKind::NotFound => Spot::Free,
        Err(_) => Spot::Other,
        Ok(_) if own == Some(to) => Spot::Same,
        Ok(_) if own.is_some_and(|path| is_respelling(path, to)) => Spot::Free,
        Ok(_) if hash_path(to).is_ok_and(|there| there == hash) => Spot::Same,
        Ok(_) => Spot::Other,
    }
}
