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
        tiling: Default::default(),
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

#[test]
fn bench_placement_capture_and_focus_gate_excluded_apps_across_platforms() {
    use std::cell::{Cell, RefCell};
    use std::time::{Duration, Instant};

    use crate::runtime::action::PlatformTargets;
    use crate::workspace::layout::{
        CapturedAssignment, EXCLUDED_PLACEMENT, RunningApp, WindowIdentity, capture,
    };

    struct IdentityDesktop {
        windows: Vec<(AppId, Window<u32>, WindowIdentity)>,
        placed: RefCell<Vec<u32>>,
        sent: RefCell<Vec<(u32, String)>>,
        focused: RefCell<Vec<u32>>,
        capture_calls: Cell<usize>,
    }

    impl WindowAccess for IdentityDesktop {
        type Handle = u32;

        fn routes_desks(&self) -> bool {
            true
        }

        fn capture_assignment(&self, _: &Self::Handle) -> (CapturedAssignment, Option<Rect>) {
            self.capture_calls.set(self.capture_calls.get() + 1);
            (
                CapturedAssignment::Managed {
                    desk: "Code".into(),
                    order: 0,
                },
                None,
            )
        }

        fn window_identity(&self, handle: &Self::Handle, _: &AppId) -> WindowIdentity {
            self.windows
                .iter()
                .find(|(_, w, _)| w.handle == *handle)
                .map(|(_, _, id)| id.clone())
                .unwrap_or_default()
        }

        fn windows(&self, app: &AppId) -> Result<Vec<Window<Self::Handle>>, String> {
            Ok(self
                .windows
                .iter()
                .filter(|(candidate, _, _)| candidate == app)
                .map(|(_, w, _)| Window {
                    handle: w.handle,
                    title: w.title.clone(),
                    frame: w.frame,
                })
                .collect())
        }

        fn place(&self, window: &Self::Handle, _: &AppId, _: Rect) -> Result<(), String> {
            self.placed.borrow_mut().push(*window);
            Ok(())
        }

        fn send_to_desk(&self, window: &Self::Handle, desk: &str) -> Result<(), String> {
            self.sent.borrow_mut().push((*window, desk.into()));
            Ok(())
        }

        fn focus(&self, window: &Self::Handle, _: &AppId) -> Result<(), String> {
            self.focused.borrow_mut().push(*window);
            Ok(())
        }
    }

    let make_window = |handle: u32, title: &str| Window {
        handle,
        title: title.into(),
        frame: Rect {
            x: 10,
            y: 10,
            width: 400,
            height: 300,
        },
    };
    let display = Display {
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
    };

    // 1. Capture marks excluded windows without invoking capture_assignment, while still
    // capturing a managed app with the exact same window title ("Shared").
    let mac_managed = AppId::BundleId {
        id: "com.apple.Notes".into(),
    };
    let mac_excluded = AppId::BundleId {
        id: "com.grabit.app".into(),
    };
    let mac_tiling = crate::tiling::TilingConfig::from_namespace(Some(&serde_json::json!({
        "exclude": [
            {"bundleId": "com.grabit.app"},
            {"exe": "GrabIt.exe"},
            {"aumid": "Vendor.Tool_123!App"},
            {"desktopId": "org.example.Excluded"},
            {"wmClass": "ExcludedClass"}
        ]
    })))
    .unwrap();
    let cap_desktop = IdentityDesktop {
        windows: vec![
            (
                mac_managed.clone(),
                make_window(1, "Shared"),
                WindowIdentity {
                    app: Some(mac_managed.clone()),
                    app_name: Some("Notes".into()),
                    wm_class: None,
                },
            ),
            (
                mac_excluded.clone(),
                make_window(2, "Shared"),
                WindowIdentity {
                    app: Some(mac_excluded.clone()),
                    app_name: Some("Grab-it".into()),
                    wm_class: None,
                },
            ),
        ],
        placed: RefCell::new(Vec::new()),
        sent: RefCell::new(Vec::new()),
        focused: RefCell::new(Vec::new()),
        capture_calls: Cell::new(0),
    };
    let captured = capture(
        &cap_desktop,
        std::slice::from_ref(&display),
        vec![
            RunningApp {
                app: mac_managed.clone(),
                name: "Notes".into(),
            },
            RunningApp {
                app: mac_excluded.clone(),
                name: "Grab-it".into(),
            },
        ],
        |h| Some(h.to_string()),
        Instant::now() + Duration::from_secs(5),
        Platform::Macos,
        &mac_tiling,
    );
    assert_eq!(cap_desktop.capture_calls.get(), 1);
    let grabit_row = captured.iter().find(|w| w.app_name == "Grab-it").unwrap();
    let notes_row = captured.iter().find(|w| w.app_name == "Notes").unwrap();
    assert!(grabit_row.excluded);
    assert_eq!(
        grabit_row.assignment,
        CapturedAssignment::Skipped {
            reason: EXCLUDED_PLACEMENT.into()
        }
    );
    assert!(!notes_row.excluded);
    assert!(matches!(
        notes_row.assignment,
        CapturedAssignment::Managed { .. }
    ));

    // 2. macOS Bench Launch, Switch (including no-placement focus gate), Rearrange & Reapply:
    // excluded Grab-it is skipped without moving or focusing while same-title Notes succeeds.
    let slot_notes = Placement {
        id: "p-notes".into(),
        item_id: "notes".into(),
        title: "Shared".into(),
        display_id: "screen".into(),
        rect: RelativeRect {
            x: 0,
            y: 0,
            width: 50,
            height: 100,
        },
        desk: Some("Code".into()),
    };
    let slot_grabit = Placement {
        id: "p-grabit".into(),
        item_id: "grabit".into(),
        title: "Shared".into(),
        display_id: "screen".into(),
        rect: RelativeRect {
            x: 50,
            y: 0,
            width: 50,
            height: 100,
        },
        desk: Some("Code".into()),
    };
    let notes_item = Action {
        id: "notes".into(),
        label: "Notes".into(),
        targets: PlatformTargets {
            macos: Target::App {
                app: mac_managed.clone(),
            },
            ..PlatformTargets::default()
        },
    };
    let grabit_item = Action {
        id: "grabit".into(),
        label: "Grab-it".into(),
        targets: PlatformTargets {
            macos: Target::App {
                app: mac_excluded.clone(),
            },
            ..PlatformTargets::default()
        },
    };
    let placements = [slot_notes.clone(), slot_grabit.clone()];
    let mac_plan = LayoutPlan::Selected {
        desktop: BenchDesktop {
            desktop: cap_desktop,
            routing: true,
        },
        displays: vec![display.clone()],
        placements: &placements,
        ambiguous: Default::default(),
        exact_topology: true,
        tiling: Box::new(mac_tiling.clone()),
    };

    // Switch: Notes preserved + focused; Grab-it skipped with EXCLUDED_PLACEMENT and no focus.
    let (notes_res, notes_focus) = switch_item_placements(
        &mac_plan,
        &notes_item,
        Platform::Macos,
        &ItemResult::Reused,
        false,
        || Ok(()),
    );
    let (grabit_res, grabit_focus) = switch_item_placements(
        &mac_plan,
        &grabit_item,
        Platform::Macos,
        &ItemResult::Reused,
        false,
        || Ok(()),
    );
    assert!(matches!(
        notes_res.as_slice(),
        [PlacementResult::Preserved { .. }]
    ));
    assert_eq!(notes_focus.map(|(_, h)| h), Some(1));
    assert_eq!(grabit_res, [PlacementResult::skipped(EXCLUDED_PLACEMENT)]);
    assert!(grabit_focus.is_none());

    // Switch with NO saved placement for Grab-it must still refuse activation focus!
    let empty_plan = LayoutPlan::Selected {
        desktop: BenchDesktop {
            desktop: IdentityDesktop {
                windows: vec![(
                    mac_excluded.clone(),
                    make_window(2, "Shared"),
                    WindowIdentity {
                        app: Some(mac_excluded.clone()),
                        app_name: Some("Grab-it".into()),
                        wm_class: None,
                    },
                )],
                placed: RefCell::new(Vec::new()),
                sent: RefCell::new(Vec::new()),
                focused: RefCell::new(Vec::new()),
                capture_calls: Cell::new(0),
            },
            routing: true,
        },
        displays: vec![display.clone()],
        placements: &[],
        ambiguous: Default::default(),
        exact_topology: true,
        tiling: Box::new(mac_tiling.clone()),
    };
    let (_, no_slot_focus) = switch_item_placements(
        &empty_plan,
        &grabit_item,
        Platform::Macos,
        &ItemResult::Reused,
        false,
        || Ok(()),
    );
    assert!(no_slot_focus.is_none());

    // Reapply / Rearrange: Grab-it reports Unavailable + EXCLUDED_PLACEMENT without touching desktop.
    let (reapply_status, reapply_res) =
        restore_existing_item(&mac_plan, &grabit_item, Platform::Macos, || Ok(()));
    assert_eq!(reapply_status, ItemResult::Unavailable);
    assert_eq!(reapply_res, [PlacementResult::skipped(EXCLUDED_PLACEMENT)]);
    // Launch shortfall reports Excluded · not positioned for Activity & Leader overlay.
    let bench = Profile {
        id: "work".into(),
        name: "Work".into(),
        items: vec![notes_item.clone(), grabit_item.clone()],
        color: None,
        glyph: None,
        layouts: Vec::new(),
        landing_desk: None,
        rerun_on_switch: Vec::new(),
        wayland_command: None,
    };
    let activations = Activations::default();
    let (run, generation) = activations.start_activate_run(&bench).unwrap();
    let finished = activations
        .execute_run_with_layout(
            run.id,
            generation,
            &bench.items,
            |item| {
                let res = restore_item_placements(
                    &mac_plan,
                    item,
                    Platform::Macos,
                    &ItemResult::HandedOff,
                    false,
                    || Ok(()),
                );
                (ItemResult::HandedOff, res)
            },
            |cancelled, collected| {
                activation::finalize_layout(
                    &mac_plan,
                    collected,
                    cancelled,
                    ActivationMode::Activate,
                    None,
                    || Ok(()),
                )
            },
        )
        .unwrap();
    let shortfall = finished.shortfall().unwrap();
    assert!(
        shortfall.contains("Grab-it: Excluded · not positioned"),
        "expected Launch shortfall to name excluded app, got: {shortfall}"
    );
    let LayoutPlan::Selected { desktop, .. } = &mac_plan else {
        unreachable!()
    };
    assert!(desktop.desktop.placed.borrow().iter().all(|&h| h != 2));
    assert!(desktop.desktop.sent.borrow().iter().all(|(h, _)| *h != 2));
    assert!(desktop.desktop.focused.borrow().iter().all(|&h| h != 2));

    // 3. Removing the rule lets the preserved Bench slot place Grab-it again!
    let rejoined_plan = LayoutPlan::Selected {
        desktop: BenchDesktop {
            desktop: IdentityDesktop {
                windows: vec![(
                    mac_excluded.clone(),
                    make_window(2, "Shared"),
                    WindowIdentity {
                        app: Some(mac_excluded.clone()),
                        app_name: Some("Grab-it".into()),
                        wm_class: None,
                    },
                )],
                placed: RefCell::new(Vec::new()),
                sent: RefCell::new(Vec::new()),
                focused: RefCell::new(Vec::new()),
                capture_calls: Cell::new(0),
            },
            routing: false,
        },
        displays: vec![display.clone()],
        placements: &placements,
        ambiguous: Default::default(),
        exact_topology: true,
        tiling: Box::default(),
    };
    let (rejoined_status, rejoined_res) =
        restore_existing_item(&rejoined_plan, &grabit_item, Platform::Macos, || Ok(()));
    assert_eq!(rejoined_status, ItemResult::Reused);
    assert!(matches!(
        rejoined_res.as_slice(),
        [PlacementResult::Restored { .. } | PlacementResult::Fallback { .. }]
    ));

    // 4. Windows (exe + AUMID) and Linux X11 (desktopId + WM_CLASS) placement gating,
    // plus cross-platform isolation (macOS rule does not match Windows or Linux).
    let win_exe = AppId::Exe {
        path: "C:\\Tools\\GrabIt.exe".into(),
    };
    let win_aumid = AppId::Aumid {
        id: "Vendor.Tool_123!App".into(),
    };
    let x11_desktop = AppId::DesktopId {
        id: "org.example.Excluded.desktop".into(),
    };
    let x11_wmclass = AppId::DesktopId {
        id: "org.example.Other".into(),
    };
    let cross_slots = [
        Placement {
            id: "w-exe".into(),
            item_id: "w-exe".into(),
            title: String::new(),
            display_id: "screen".into(),
            rect: RelativeRect {
                x: 0,
                y: 0,
                width: 50,
                height: 100,
            },
            desk: None,
        },
        Placement {
            id: "w-aumid".into(),
            item_id: "w-aumid".into(),
            title: String::new(),
            display_id: "screen".into(),
            rect: RelativeRect {
                x: 50,
                y: 0,
                width: 50,
                height: 100,
            },
            desk: None,
        },
        Placement {
            id: "x-desk".into(),
            item_id: "x-desk".into(),
            title: String::new(),
            display_id: "screen".into(),
            rect: RelativeRect {
                x: 0,
                y: 0,
                width: 50,
                height: 100,
            },
            desk: None,
        },
        Placement {
            id: "x-cls".into(),
            item_id: "x-cls".into(),
            title: String::new(),
            display_id: "screen".into(),
            rect: RelativeRect {
                x: 50,
                y: 0,
                width: 50,
                height: 100,
            },
            desk: None,
        },
    ];
    let cross_desktop = IdentityDesktop {
        windows: vec![
            (
                win_exe.clone(),
                make_window(10, "GrabIt"),
                WindowIdentity {
                    app: Some(win_exe.clone()),
                    ..WindowIdentity::default()
                },
            ),
            (
                win_aumid.clone(),
                make_window(11, "Tool"),
                WindowIdentity {
                    app: Some(win_aumid.clone()),
                    ..WindowIdentity::default()
                },
            ),
            (
                x11_desktop.clone(),
                make_window(12, "Excluded"),
                WindowIdentity::default(),
            ),
            (
                x11_wmclass.clone(),
                make_window(13, "Other"),
                WindowIdentity {
                    wm_class: Some("ExcludedClass".into()),
                    ..WindowIdentity::default()
                },
            ),
        ],
        placed: RefCell::new(Vec::new()),
        sent: RefCell::new(Vec::new()),
        focused: RefCell::new(Vec::new()),
        capture_calls: Cell::new(0),
    };
    let cross_plan = LayoutPlan::Selected {
        desktop: cross_desktop,
        displays: vec![display],
        placements: &cross_slots,
        ambiguous: Default::default(),
        exact_topology: true,
        tiling: Box::new(mac_tiling),
    };
    let item_for = |id: &str, platform: Platform, app: AppId| {
        let mut targets = PlatformTargets::default();
        match platform {
            Platform::Windows => targets.windows = Target::App { app },
            Platform::Linux => targets.linux = Target::App { app },
            Platform::Macos => targets.macos = Target::App { app },
        }
        Action {
            id: id.into(),
            label: id.into(),
            targets,
        }
    };
    for (id, platform, app) in [
        ("w-exe", Platform::Windows, win_exe),
        ("w-aumid", Platform::Windows, win_aumid),
        ("x-desk", Platform::Linux, x11_desktop),
        ("x-cls", Platform::Linux, x11_wmclass),
    ] {
        let item = item_for(id, platform, app);
        let (status, res) = restore_existing_item(&cross_plan, &item, platform, || Ok(()));
        assert_eq!(status, ItemResult::Unavailable, "expected {id} excluded");
        assert_eq!(res, [PlacementResult::skipped(EXCLUDED_PLACEMENT)]);
    }
    let LayoutPlan::Selected { desktop, .. } = &cross_plan else {
        unreachable!()
    };
    assert!(desktop.placed.borrow().is_empty());

    // 5. read_tiling_config loads [[exclude]] from tiling.toml even when management is off.
    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::new(dir.path().to_path_buf());
    std::fs::write(
        dir.path().join("tiling.toml"),
        "version = 1\n[[exclude]]\nbundleId = \"com.grabit.app\"\n",
    )
    .unwrap();
    let loaded = read_tiling_config(&store);
    assert!(loaded.excludes_macos(Some("com.grabit.app"), "Grab-it"));
}

#[test]
fn app_rules_save_on_the_current_file_keep_its_spelling_and_refuse_stale_or_broken_files() {
    use crate::tiling::rule_edit::RuleChange;
    use crate::tiling::rules::{AppPlacementRule, AppRule};

    let dir = tempfile::tempdir().unwrap();
    let store = ConfigStore::new(dir.path().to_path_buf());
    let text = "version = 1\ninner = 6 # snug\n\n# Rider floats\n[[float]]\nbundleId = 'com.jetbrains.rider'\n";
    std::fs::write(dir.path().join("tiling.toml"), text).unwrap();
    let rider = || AppRule {
        bundle_id: Some("com.jetbrains.rider".into()),
        ..AppRule::default()
    };
    let change = |rule| RuleChange {
        label: Some("Rider".into()),
        apps: vec![rider()],
        rule,
        remove: Vec::new(),
    };
    let before = app_rules(&store, Vec::new()).unwrap();
    assert_eq!(before.problem, None);
    assert_eq!(before.float, [rider()]);
    assert_eq!(before.folder, dir.path().to_string_lossy());

    save_app_rule(
        &store,
        &before.revision,
        &change(AppPlacementRule::ExcludeFromManagement),
    )
    .unwrap();
    let after = app_rules(&store, Vec::new()).unwrap();
    assert!(after.float.is_empty());
    assert_eq!(after.exclude.len(), 1);
    assert_eq!(after.exclude[0].label.as_deref(), Some("Rider"));
    let saved = std::fs::read_to_string(dir.path().join("tiling.toml")).unwrap();
    assert!(saved.contains("inner = 6 # snug"), "{saved}");
    // Bench runs and the manager read the same rule.
    assert!(read_tiling_config(&store).excludes_macos(Some("com.jetbrains.rider"), "Rider"));

    // A save from an older read is refused instead of undoing the newer one.
    let stale = save_app_rule(
        &store,
        &before.revision,
        &change(AppPlacementRule::UseWorkspaceLayout),
    );
    assert!(stale.unwrap_err().contains("changed outside Nimble"));
    // A bad request says what is wrong, without the configuration prefix.
    let empty = RuleChange {
        apps: Vec::new(),
        ..change(AppPlacementRule::FloatOnWorkspace)
    };
    assert_eq!(
        save_app_rule(&store, &after.revision, &empty).unwrap_err(),
        "Choose an app for the rule."
    );

    // A broken file shows the rules from its last good copy and can't be saved over.
    std::fs::write(dir.path().join("tiling.toml"), "version = 1\n[[exclude]\n").unwrap();
    let broken = app_rules(&store, Vec::new()).unwrap();
    assert!(
        broken
            .problem
            .as_deref()
            .is_some_and(|p| p.contains("last good copy")),
        "{:?}",
        broken.problem
    );
    assert_eq!(broken.exclude.len(), 1);
    assert!(
        save_app_rule(
            &store,
            &broken.revision,
            &change(AppPlacementRule::UseWorkspaceLayout)
        )
        .is_err()
    );

    // Settings Nimble can't read give no rules and say why.
    std::fs::write(
        dir.path().join("tiling.toml"),
        "version = 1\ninner = 'wide'\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("tiling.last-good.toml"),
        "version = 1\ninner = 'wide'\n",
    )
    .unwrap();
    let unreadable = app_rules(&store, Vec::new()).unwrap();
    assert!(
        unreadable
            .problem
            .as_deref()
            .is_some_and(|p| p.contains("in your editor"))
    );
    assert!(unreadable.exclude.is_empty());
}
