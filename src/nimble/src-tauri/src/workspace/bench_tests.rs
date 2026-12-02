//! Display-free checks of the same bench adapters used by Switch and Reapply.
use std::cell::{Cell, RefCell};

use super::*;
use crate::runtime::action::{Action, PlatformTargets, Target};
use layout::{Display, Placement, PlacementResult, Rect, RelativeRect, Window};

#[derive(Default)]
struct FakeDesktop {
    sent: RefCell<Vec<(u32, String)>>,
    placed: RefCell<Vec<u32>>,
    failure: Option<String>,
    recovery_pending: Cell<bool>,
}

impl WindowAccess for FakeDesktop {
    type Handle = u32;
    fn windows(&self, _: &AppId) -> Result<Vec<Window<u32>>, String> {
        Ok([(1, "Main"), (2, "Other")]
            .into_iter()
            .map(|(handle, title)| Window {
                handle,
                title: title.into(),
                frame: Rect {
                    x: 50,
                    y: 50,
                    width: 200,
                    height: 200,
                },
            })
            .collect())
    }
    fn place(&self, window: &u32, _: &AppId, _: Rect) -> Result<(), String> {
        self.placed.borrow_mut().push(*window);
        Ok(())
    }
    fn send_to_desk(&self, window: &u32, desk: &str) -> Result<(), String> {
        if let Some(reason) = &self.failure {
            return Err(reason.clone());
        }
        self.sent.borrow_mut().push((*window, desk.into()));
        Ok(())
    }
    fn place_bench_frame(&self, window: &u32, app: &AppId, rect: Rect) -> Result<(), String> {
        if self.recovery_pending.get() {
            return Err("Restore the pending desk windows before placing a bench window.".into());
        }
        self.place(window, app, rect)
    }
    fn routes_desks(&self) -> bool {
        true
    }
}

fn editor() -> Action {
    Action {
        id: "editor".into(),
        label: "Editor".into(),
        targets: PlatformTargets {
            linux: Target::App {
                app: AppId::DesktopId {
                    id: "editor.desktop".into(),
                },
            },
            ..Default::default()
        },
    }
}

fn slots() -> Vec<Placement> {
    [("Main", "dev"), ("Other", "chat"), ("Missing", "dev")]
        .into_iter()
        .enumerate()
        .map(|(id, (title, desk))| Placement {
            id: id.to_string(),
            item_id: "editor".into(),
            title: title.into(),
            display_id: "screen".into(),
            rect: RelativeRect {
                x: 0,
                y: 0,
                width: 50,
                height: 100,
            },
            desk: Some(desk.into()),
        })
        .collect()
}

fn plan(
    slots: &[Placement],
    routing: bool,
    failure: Option<String>,
) -> LayoutPlan<'_, BenchDesktop<FakeDesktop>> {
    LayoutPlan::Selected {
        desktop: BenchDesktop {
            desktop: FakeDesktop {
                failure,
                ..Default::default()
            },
            routing,
        },
        displays: vec![Display {
            id: "screen".into(),
            name: "Main".into(),
            primary: true,
            work_area: Rect {
                x: 0,
                y: 0,
                width: 1000,
                height: 800,
            },
            #[cfg(target_os = "macos")]
            app_kit: None,
        }],
        placements: slots,
        ambiguous: Default::default(),
        exact_topology: true,
    }
}

fn desktop<'a>(plan: &'a LayoutPlan<'_, BenchDesktop<FakeDesktop>>) -> &'a FakeDesktop {
    let LayoutPlan::Selected { desktop, .. } = plan else {
        panic!("selected plan required")
    };
    &desktop.desktop
}

#[test]
fn routed_bench_without_a_desk_target_obeys_the_saved_frame_guard() {
    let mut slots = slots();
    slots.truncate(1);
    slots[0].desk = None;
    let plan = plan(&slots, true, None);
    desktop(&plan).recovery_pending.set(true);
    let (_, results) = restore_existing_item(&plan, &editor(), Platform::Linux, || Ok(()));
    assert!(
        matches!(&results[0], PlacementResult::Skipped { message } if message.contains("pending desk windows"))
    );
    assert!(desktop(&plan).placed.borrow().is_empty());
}

#[test]
fn warm_switch_preserves_open_slots_but_new_windows_and_reapply_route() {
    let slots = slots();
    let plan = plan(&slots, true, None);
    let (kept, _) = switch_item_placements(
        &plan,
        &editor(),
        Platform::Linux,
        &ItemResult::Reused,
        false,
        || Ok(()),
    );
    assert!(matches!(kept[0], PlacementResult::Preserved { .. }));
    assert!(matches!(kept[2], PlacementResult::Skipped { .. }));
    assert!(desktop(&plan).sent.borrow().is_empty());
    assert!(desktop(&plan).placed.borrow().is_empty());

    let (new, _) = switch_item_placements(
        &plan,
        &editor(),
        Platform::Linux,
        &ItemResult::HandedOff,
        false,
        || Ok(()),
    );
    assert!(
        matches!(&new[0], PlacementResult::Restored { message } if message.contains("workspace 'dev'"))
    );
    assert!(matches!(new[2], PlacementResult::Skipped { .. }));
    assert_eq!(
        *desktop(&plan).sent.borrow(),
        [(1, "dev".into()), (2, "chat".into())]
    );
    assert!(
        desktop(&plan).placed.borrow().is_empty(),
        "the desk's tiler, not saved percentages, owns routed slots"
    );

    desktop(&plan).sent.borrow_mut().clear();
    let (status, results) = restore_existing_item(&plan, &editor(), Platform::Linux, || Ok(()));
    assert_eq!(status, ItemResult::Reused);
    assert_eq!(results.len(), 3);
    assert_eq!(
        *desktop(&plan).sent.borrow(),
        [(1, "dev".into()), (2, "chat".into())]
    );
}

#[test]
fn unavailable_desks_fall_back_per_monitor_and_report_the_reason() {
    let slots = slots();
    for reason in [
        "disabled",
        "Window management is paused.",
        "conflict",
        "permissionRequired",
        "Unknown desk.",
        "unsupported",
    ] {
        let plan = plan(&slots[..1], true, Some(reason.into()));
        let (_, results) = restore_existing_item(&plan, &editor(), Platform::Linux, || Ok(()));
        assert!(
            matches!(&results[0], PlacementResult::Fallback { message } if message.contains(reason) && message.contains("unchanged"))
        );
        assert_eq!(*desktop(&plan).placed.borrow(), [1]);
        assert!(desktop(&plan).sent.borrow().is_empty());
        assert!(matches!(
            activation::finalize_layout(
                &plan,
                &results,
                false,
                ActivationMode::Restore,
                None,
                || Ok(())
            ),
            Some(layout::LayoutOutcome::Partial { .. })
        ));
    }
}

#[test]
fn explicit_recipe_and_cancelled_slots_never_route() {
    let slots = slots();
    let recipe = plan(&slots[..1], false, None);
    restore_existing_item(&recipe, &editor(), Platform::Linux, || Ok(()));
    assert_eq!(*desktop(&recipe).placed.borrow(), [1]);
    assert!(desktop(&recipe).sent.borrow().is_empty());
    let cancelled = plan(&slots[..1], true, None);
    let (_, results) = restore_existing_item(&cancelled, &editor(), Platform::Linux, || {
        Err(CANCELLED.into())
    });
    assert!(matches!(results[0], PlacementResult::Skipped { .. }));
    assert!(desktop(&cancelled).sent.borrow().is_empty());
    assert!(desktop(&cancelled).placed.borrow().is_empty());
}

#[test]
fn stale_late_windows_route_but_do_not_finish_the_old_switch() {
    let slots = slots();
    let plan = plan(&slots[..1], true, None);
    let profile = |id: &str| Profile {
        id: id.into(),
        name: id.into(),
        items: vec![editor()],
        color: None,
        glyph: None,
        layouts: Vec::new(),
        landing_desk: Some("dev".into()),
        rerun_on_switch: Vec::new(),
        wayland_command: None,
    };
    let activations = Activations::default();
    let a = profile("a");
    let b = profile("b");
    let (run, generation) = activations.start_switch_run(&a).unwrap();
    let finished = std::cell::Cell::new(false);
    let outcome = activations.execute_run_with_layout(
        run.id,
        generation,
        &a.items,
        |_| {
            activations.start_switch_run(&b).unwrap();
            let (results, _) = switch_item_placements(
                &plan,
                &editor(),
                Platform::Linux,
                &ItemResult::HandedOff,
                false,
                || check_switch_placement(&activations, run.id, generation, || Ok(())),
            );
            (ItemResult::HandedOff, results)
        },
        |_, _| {
            finished.set(true);
            None
        },
    );
    assert!(outcome.is_none());
    assert!(!finished.get());
    assert_eq!(*desktop(&plan).sent.borrow(), [(1, "dev".into())]);
    assert!(
        check_switch_placement(&activations, run.id, generation, || Err(MOVED.into())).is_err()
    );
    let current = activations.current().unwrap();
    activations.cancel(current.id);
    // A currently cancelled run must not place another slot.
    assert!(check_switch_placement(&activations, current.id, generation + 1, || Ok(())).is_err());
}
