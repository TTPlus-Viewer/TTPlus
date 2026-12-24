// Original copyright notices of the code this file ports or follows, from the
// Second Life viewer and Firestorm sources (indra/):
//   newview/llattachmentsmgr.cpp, newview/llattachmentsmgr.h,
//   newview/llviewermenu.cpp, newview/llviewerregion.cpp,
//   newview/llviewerregion.h
//     Copyright (C) 2010-2014, Linden Research, Inc.
//     originally LGPL 2.1 only
// Firestorm's changes to these sources: Copyright (C) The Phoenix Firestorm
// Project, Inc. Translated to Rust and modified by the Aurora Viewer
// contributors from October 2026 on (dates in the Git history). LGPL 2.1 code
// is distributed here under GPL-3.0-or-later.
// See NOTICE.md.

//! "Reload avatar", in the right-click menu of an avatar, ours or another's:
//! every refresh the viewer has for an avatar, in one entry. The Legacy
//! Viewer has no such entry; each step is one of its own, in
//! indra/newview/llviewermenu.cpp unless named (originally LGPL 2.1):
//!
//! - its bakes downloaded again and its appearance asked anew
//!   (avatar_tex_refresh, Avatar.TexRefresh); ours is first baked again by
//!   the server (handle_rebake_textures, Advanced.RebakeTextures);
//! - ours only: every object we wear asked again on its point
//!   (LLAttachmentsMgr::refreshAttachments, indra/newview/llattachmentsmgr.cpp);
//! - the textures of every worn object downloaded again
//!   (handle_object_tex_refresh, Object.TexRefresh);
//! - every worn mesh through its highest level of detail (reset_mesh_lod),
//!   with its session copy discarded and fetched from the asset service
//!   again (`MeshStreamer::reload`), as a stronger local recovery;
//! - every server glTF material of a worn object fetched again, bypassing
//!   a failed or stale cached result;
//! - the avatar and every worn prim asked again from the simulator, as a
//!   cache miss is (RequestMultipleObjects, LLViewerRegion::requestCacheMisses
//!   in indra/newview/llviewerregion.cpp); that brings the root prim of
//!   what never came and not its linked prims, so the region of another's
//!   avatar is also asked for everything for a moment (app/worn_complete.rs);
//! - its skeleton reset, its animations kept (LLAvatarResetSkeleton).
//! - two bounded follow-up passes catch late attachments.
//!
//! Another resident's avatar is reloaded on our screen only: the protocol
//! lets no viewer have someone else's outfit baked again.
use super::App;
use crate::world::objects::ObjKey;
use aurora_net::{NetCommand, RegionHandle};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// A reload downloads every bake and worn texture again: asked again this
/// soon, it would only redo what is still on its way. LLAttachmentsMgr's
/// MIN_RETRY_REQUEST_TIME, the guard of the attachments' step.
const RELOAD_AGAIN_AFTER: Duration = Duration::from_secs(5);
/// Spread a busy region's object and asset requests over several frames.
const RELOAD_ALL_INTERVAL: Duration = Duration::from_millis(200);
/// Appearance and attachment replies arrive after the first pass. Revisit
/// the selected avatar twice so newly announced/rezzed worn objects receive
/// the same asset recovery instead of being missed by the original click.
const RECOVERY_DELAYS: [Duration; 2] = [Duration::from_millis(1_200), Duration::from_secs(4)];
/// Let the final pass receive asset replies before recording its outcome.
const DIAGNOSTIC_DELAY: Duration = Duration::from_secs(8);
/// Area Search's 360-degree interest stream gave the simulator enough time
/// to send missing attachments in the human's grid test. Hold it briefly
/// for a direct Reload avatar too, then restore the ordinary camera stream.
const RELOAD_INTEREST_DURATION: Duration = Duration::from_secs(15);

/// When each avatar was last reloaded.
#[derive(Default)]
pub(super) struct Reloads {
    recent: HashMap<Uuid, Instant>,
    pending: VecDeque<Uuid>,
    next: Option<Instant>,
    followups: VecDeque<(Instant, Uuid, u8)>,
    diagnostics: VecDeque<(Instant, Uuid)>,
    interest_until: Option<Instant>,
    seen_roots: HashMap<Uuid, std::collections::HashSet<Uuid>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QueueResult {
    Empty,
    Busy,
    Started(usize),
}

impl Reloads {
    /// Whether `id` may be reloaded at `now`; if so, the reload is counted.
    fn begin(&mut self, id: Uuid, now: Instant) -> bool {
        self.recent.retain(|_, at| now.duration_since(*at) < RELOAD_AGAIN_AFTER);
        if self.recent.contains_key(&id) {
            return false;
        }
        self.recent.insert(id, now);
        self.interest_until = Some(now + RELOAD_INTEREST_DURATION);
        true
    }

    pub(super) fn interest_active(&self, now: Instant) -> bool {
        self.interest_until.is_some_and(|until| now < until)
    }

    fn queue(&mut self, ids: impl IntoIterator<Item = Uuid>, now: Instant) -> QueueResult {
        if !self.pending.is_empty() {
            return QueueResult::Busy;
        }
        self.recent.retain(|_, at| now.duration_since(*at) < RELOAD_AGAIN_AFTER);
        self.pending = ids.into_iter().filter(|id| !id.is_nil() && !self.recent.contains_key(id)).collect();
        if self.pending.is_empty() {
            return QueueResult::Empty;
        }
        self.next = Some(now);
        QueueResult::Started(self.pending.len())
    }

    fn due(&mut self, now: Instant) -> Option<(Uuid, bool)> {
        if self.next.is_none_or(|next| now < next) {
            return None;
        }
        let id = self.pending.pop_front()?;
        let finished = self.pending.is_empty();
        self.next = (!finished).then_some(now + RELOAD_ALL_INTERVAL);
        Some((id, finished))
    }

    fn schedule_recovery(&mut self, id: Uuid, now: Instant) {
        self.followups.retain(|(_, queued, _)| *queued != id);
        self.followups.extend(
            RECOVERY_DELAYS
                .into_iter()
                .enumerate()
                .map(|(pass, delay)| (now + delay, id, pass as u8 + 2)),
        );
        self.diagnostics.retain(|(_, queued)| *queued != id);
        self.diagnostics.push_back((now + DIAGNOSTIC_DELAY, id));
    }

    fn diagnostic_due(&mut self, now: Instant) -> Option<Uuid> {
        let at = self.diagnostics.iter().position(|(due, _)| now >= *due)?;
        self.diagnostics.remove(at).map(|(_, id)| id)
    }

    fn recovery_due(&mut self, now: Instant) -> Option<(Uuid, u8)> {
        let at = self.followups.iter().position(|(due, _, _)| now >= *due)?;
        let (_, id, pass) = self.followups.remove(at)?;
        Some((id, pass))
    }

    fn asset_roots(&mut self, id: Uuid, roots: &[Uuid], pass: u8) -> Vec<Uuid> {
        let seen = self.seen_roots.entry(id).or_default();
        if pass == 1 {
            seen.clear();
        }
        let fresh: Vec<_> = roots.iter().copied().filter(|root| seen.insert(*root)).collect();
        if pass as usize > RECOVERY_DELAYS.len() {
            self.seen_roots.remove(&id);
        }
        fresh
    }
}

impl App {
    pub(super) fn reload_avatar(&mut self, id: Uuid) {
        self.reload_avatar_inner(id, true);
    }

    fn reload_avatar_inner(&mut self, id: Uuid, notice: bool) {
        if !self.in_world() || id.is_nil() {
            return;
        }
        if self.world.objects.index_of_uuid(&id).is_none() {
            return;
        }
        let name = self.world.social.display_name_of(&id);
        let started = Instant::now();
        if !self.avatar_reloads.begin(id, started) {
            if notice {
                self.world.system_message(aurora_i18n::tr!("avatar-reload-wait", name = name));
            }
            return;
        }
        self.sync_interest_list_mode();
        self.reload_avatar_pass(id, notice, 1);
        self.avatar_reloads.schedule_recovery(id, started);
    }

    fn reload_avatar_pass(&mut self, id: Uuid, notice: bool, pass: u8) {
        if !self.in_world() || id.is_nil() {
            return;
        }
        let Some(avatar) = self.world.objects.index_of_uuid(&id) else {
            return;
        };
        let me = id == self.world.agent_id;
        let name = self.world.social.display_name_of(&id);
        if pass == 1 {
            self.scene.restart_avatar_loading(id, Instant::now());
        }
        if me {
            // the server bakes our outfit again, then our bakes are
            // downloaded again (refresh_avatar_textures)
            if pass == 1 {
                self.rebake();
                self.refresh_attachments();
            } else {
                self.refresh_avatar_textures(id);
            }
        } else {
            self.refresh_avatar_textures(id);
        }
        let roots = super::inspect::worn_roots(&self.world, &id);
        let asset_roots = self.avatar_reloads.asset_roots(id, &roots, pass);
        for root in &asset_roots {
            self.refresh_object_textures(*root);
        }
        let prims: Vec<usize> = roots
            .iter()
            .filter_map(|root| self.world.objects.index_of_uuid(root))
            .flat_map(|root| crate::build::family(&self.world, root))
            .collect();
        let asset_prims: std::collections::HashSet<usize> = asset_roots
            .iter()
            .filter_map(|root| self.world.objects.index_of_uuid(root))
            .flat_map(|root| crate::build::family(&self.world, root))
            .collect();
        let mut meshes = 0;
        let mut material_ids = std::collections::HashSet::new();
        for &prim in &asset_prims {
            let object = self.world.objects.get(prim);
            let mesh = object
                .map(|o| o.visual_volume())
                .filter(|v| v.is_mesh())
                .and_then(|v| v.sculpt.map(|s| s.texture));
            if let Some(object) = object {
                material_ids.extend(
                    object
                        .extra
                        .render_materials
                        .iter()
                        .map(|(_, material)| *material)
                        .filter(|material| !material.is_nil()),
                );
            }
            if let Some(mesh) = mesh
                && self.scene.meshes.reload(&mesh)
            {
                meshes += 1;
            }
        }
        let materials = material_ids.iter().filter(|id| self.scene.materials.reload(id)).count();
        self.scene.reset_mesh_lods(&mut self.world, &asset_roots, Instant::now());
        let keys: Vec<ObjKey> = std::iter::once(avatar)
            .chain(prims.iter().copied())
            .filter_map(|i| self.world.objects.get(i).map(|o| o.key))
            .collect();
        for (handle, local_ids) in object_requests(&keys) {
            self.send(NetCommand::RequestObjects { handle, local_ids });
        }
        self.reset_skeleton(id, false);
        if !me {
            self.worn_complete_reload(id);
        }
        log::info!(
            "reload avatar {id} pass {pass}: {} worn objects, {} prims asked again, {meshes} mesh and {materials} material assets downloaded from source",
            roots.len(),
            keys.len()
        );
        let text = if me {
            aurora_i18n::tr!("avatar-reload-self").to_string()
        } else {
            aurora_i18n::tr!("avatar-reload-other", name = name).to_string()
        };
        if notice {
            self.world.system_message(text);
        }
    }

    pub(super) fn reload_all_avatars(&mut self) {
        if !self.in_world() {
            return;
        }
        let ids: Vec<Uuid> = self.world.objects.avatars().map(|(_, avatar)| avatar.full_id).collect();
        match self.avatar_reloads.queue(ids, Instant::now()) {
            QueueResult::Started(count) => self
                .world
                .system_message(aurora_i18n::tr!("avatar-reload-all-start", count = count.to_string())),
            QueueResult::Busy => self.world.system_message(aurora_i18n::tr!("avatar-reload-all-busy")),
            QueueResult::Empty => self.world.system_message(aurora_i18n::tr!("avatar-reload-all-empty")),
        }
    }

    pub(super) fn update_avatar_reloads(&mut self) {
        if let Some((id, pass)) = self.avatar_reloads.recovery_due(Instant::now()) {
            self.reload_avatar_pass(id, false, pass);
        }
        if let Some(id) = self.avatar_reloads.diagnostic_due(Instant::now()) {
            self.log_avatar_reload_diagnostic(id);
        }
        let Some((id, finished)) = self.avatar_reloads.due(Instant::now()) else {
            return;
        };
        self.reload_avatar_inner(id, false);
        if finished {
            self.world.system_message(aurora_i18n::tr!("avatar-reload-all-complete"));
        }
    }

    fn log_avatar_reload_diagnostic(&self, id: Uuid) {
        if !self.in_world() || self.world.objects.index_of_uuid(&id).is_none() {
            log::info!("reload avatar {id} diagnostic: avatar no longer in the region");
            return;
        }
        let Some(renderer) = self.gfx.as_ref().map(|gfx| &gfx.renderer) else {
            log::info!("reload avatar {id} diagnostic: renderer unavailable");
            return;
        };
        let ids = crate::world::inventory::asset_ids::AssetIds::diagnostics(&self.world);
        log::info!(
            "reload avatar {id} diagnostic after final pass: bakes, worn objects, geometry, faces and texture download states follow"
        );
        let mut detail_budget = 80;
        self.scene
            .log_attachments(&self.world, id, renderer, &|_| None, &ids, Some(&mut detail_budget));
        log::info!("reload avatar {id} diagnostic end");
    }

    /// AURORA_DEMO_RELOAD_AVATAR=other|self: the right-click menu of the
    /// demo's other avatar (or ours) at frame 700, "Reload avatar" chosen at
    /// 740, then again at 760, too soon (docs/TESTING.md).
    pub(super) fn demo_reload_avatar_steps(&mut self) {
        if !self.demo {
            return;
        }
        let Ok(mode) = std::env::var("AURORA_DEMO_RELOAD_AVATAR") else {
            return;
        };
        let all = mode.trim() == "all";
        let own = mode.trim() == "self";
        let target = if own { self.world.agent_id } else { crate::demo::DEMO_LOUP };
        match self.frame_count {
            700 => {
                if let Some(idx) = self.world.objects.index_of_uuid(&target)
                    && let Some((pos, _, _)) = crate::scene::Scene::object_transform(&self.world, idx, Instant::now(), 0)
                    && let Some((x, y)) = self.build.cam.project_px(pos)
                {
                    let ppp = self.egui_ctx.pixels_per_point().max(0.1);
                    self.context_menu = Some(crate::ui::context::ContextMenu {
                        pos: egui::pos2(x / ppp, y / ppp),
                        point: pos,
                        target: crate::ui::context::Target::Avatar {
                            id: target,
                            own,
                            attachment: None,
                        },
                        pie_path: Vec::new(),
                        pie_input_frame: None,
                    });
                }
            }
            740 | 760 => {
                self.context_menu = None;
                self.build.release_menu_selection(&self.world);
                self.on_ctx_action(if all {
                    crate::ui::context::CtxAction::ReloadAllAvatars
                } else {
                    crate::ui::context::CtxAction::ReloadAvatar(target)
                });
            }
            _ => {}
        }
    }
}

/// RequestMultipleObjects of these objects, one per region, each local id
/// once, in the order given (the avatar first).
fn object_requests(keys: &[ObjKey]) -> Vec<(RegionHandle, Vec<u32>)> {
    let mut out: Vec<(RegionHandle, Vec<u32>)> = Vec::new();
    for key in keys {
        let at = match out.iter().position(|(handle, _)| *handle == key.region) {
            Some(at) => at,
            None => {
                out.push((key.region, Vec::new()));
                out.len() - 1
            }
        };
        if !out[at].1.contains(&key.local_id) {
            out[at].1.push(key.local_id);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(region: RegionHandle, local_id: u32) -> ObjKey {
        ObjKey { region, local_id }
    }

    #[test]
    fn requests_go_one_per_region_with_each_object_once() {
        let keys = [key(1, 10), key(1, 11), key(2, 20), key(1, 10), key(2, 21)];
        assert_eq!(object_requests(&keys), vec![(1, vec![10, 11]), (2, vec![20, 21])]);
        assert!(object_requests(&[]).is_empty());
    }

    #[test]
    fn an_avatar_is_reloaded_again_only_after_a_few_seconds() {
        let mut reloads = Reloads::default();
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let t = Instant::now();
        assert!(reloads.begin(a, t));
        assert!(reloads.interest_active(t));
        assert!(!reloads.begin(a, t + Duration::from_secs(1)), "too soon");
        assert!(reloads.begin(b, t + Duration::from_secs(1)), "each avatar its own");
        assert!(reloads.begin(a, t + RELOAD_AGAIN_AFTER));
        assert!(reloads.interest_active(t + RELOAD_AGAIN_AFTER + RELOAD_INTEREST_DURATION - Duration::from_millis(1)));
        assert!(!reloads.interest_active(t + RELOAD_AGAIN_AFTER + RELOAD_INTEREST_DURATION));
    }

    #[test]
    fn all_avatars_are_paced_and_cannot_start_twice() {
        let mut reloads = Reloads::default();
        let t = Instant::now();
        assert_eq!(reloads.queue([Uuid::nil()], t), QueueResult::Empty);
        assert_eq!(reloads.queue([Uuid::from_u128(1), Uuid::from_u128(2)], t), QueueResult::Started(2));
        assert_eq!(reloads.queue([Uuid::from_u128(3)], t), QueueResult::Busy);
        assert_eq!(reloads.due(t), Some((Uuid::from_u128(1), false)));
        assert_eq!(reloads.due(t + RELOAD_ALL_INTERVAL / 2), None);
        assert_eq!(reloads.due(t + RELOAD_ALL_INTERVAL), Some((Uuid::from_u128(2), true)));
    }

    #[test]
    fn recovery_revisits_late_attachments_without_redownloading_known_ones() {
        let mut reloads = Reloads::default();
        let avatar = Uuid::from_u128(1);
        let (first, late) = (Uuid::from_u128(10), Uuid::from_u128(11));
        let now = Instant::now();
        reloads.schedule_recovery(avatar, now);
        assert_eq!(reloads.asset_roots(avatar, &[first], 1), vec![first]);
        assert_eq!(reloads.recovery_due(now), None);
        assert_eq!(reloads.recovery_due(now + RECOVERY_DELAYS[0]), Some((avatar, 2)));
        assert_eq!(reloads.asset_roots(avatar, &[first, late], 2), vec![late]);
        assert!(reloads.asset_roots(avatar, &[first, late], 3).is_empty());
        assert!(!reloads.seen_roots.contains_key(&avatar), "final pass releases temporary state");
    }

    #[test]
    fn diagnostic_waits_for_recovery_and_restarts_with_a_new_reload() {
        let mut reloads = Reloads::default();
        let avatar = Uuid::from_u128(1);
        let now = Instant::now();
        reloads.schedule_recovery(avatar, now);
        assert_eq!(reloads.diagnostic_due(now + RECOVERY_DELAYS[1]), None);
        reloads.schedule_recovery(avatar, now + Duration::from_secs(6));
        assert_eq!(reloads.diagnostic_due(now + DIAGNOSTIC_DELAY), None);
        assert_eq!(
            reloads.diagnostic_due(now + Duration::from_secs(6) + DIAGNOSTIC_DELAY),
            Some(avatar)
        );
        assert_eq!(reloads.diagnostic_due(now + Duration::from_secs(20)), None);
    }
}
