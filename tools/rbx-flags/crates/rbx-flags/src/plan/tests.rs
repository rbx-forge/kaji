use std::fs;

use serde_json::json;

use super::*;
use crate::config::Project;
use crate::machine::fake::FakeMachine;
use crate::qvariant;

const NOW: Utc = Utc(1_796_814_000);

fn project(policy_extra: &str, body: &str) -> Project {
    let policy = format!(
        "[policy]\nfile = \"shared\"\nlegacy = \"report\"\nforeign = \"keep\"\nstudio_running = \"refuse\"\n{policy_extra}"
    );
    // A later policy key of the same name replaces the default one.
    let mut lines: Vec<String> = Vec::new();
    for line in policy.lines() {
        if let Some((key, _)) = line.split_once(" = ") {
            lines.retain(|l| !l.starts_with(&format!("{key} = ")));
        }
        lines.push(line.to_string());
    }
    Project::parse(&format!("{}\n{body}", lines.join("\n"))).unwrap()
}

fn flag(name: &str, value: &str) -> String {
    format!("[flags.{name}]\nvalue = {value}\nreason = \"test\"\n")
}

fn beta(id: &str, enabled: bool) -> String {
    format!("[betas.{id}]\nenabled = {enabled}\nreason = \"test\"\n")
}

fn write_settings(machine: &FakeMachine, text: &str) {
    let file = &machine.paths.settings_file;
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn settings(machine: &FakeMachine) -> serde_json::Value {
    serde_json::from_slice(&fs::read(&machine.paths.settings_file).unwrap()).unwrap()
}

fn apply(
    machine: &FakeMachine,
    project: &Project,
    options: Options,
) -> Result<(Plan, Done), Error> {
    let snap = Snapshot::read(machine)?;
    let plan = plan_apply(project, &snap, options, NOW)?;
    let done = execute(&plan, machine, NOW).map_err(|stopped| {
        assert!(!stopped.done.wrote_anything(), "a refusal writes nothing");
        stopped.error
    })?;
    Ok((plan, done))
}

fn row<'a>(plan: &'a Plan, name: &str) -> &'a FlagRow {
    plan.flags.iter().find(|r| r.name == name).unwrap()
}

fn with_betas(machine: &FakeMachine) {
    *machine.betas.borrow_mut() = Some(qvariant::wrap_registry(&qvariant::tests::sample_betas()));
}

#[test]
fn a_first_apply_writes_native_values_and_a_second_changes_nothing() {
    let machine = FakeMachine::new();
    let project = project(
        "",
        &(flag("FFlagRenderSurfaceAppearanceLocalAssets", "true") + &flag("FIntLimit", "4")),
    );
    let (plan, done) = apply(&machine, &project, Options::default()).unwrap();
    assert!(done.wrote_flags);
    assert!(
        done.backups.is_empty(),
        "no file before, nothing to back up"
    );
    assert!(plan.drift());
    assert_eq!(
        settings(&machine),
        json!({"FFlagRenderSurfaceAppearanceLocalAssets": true, "FIntLimit": 4})
    );
    let ledger = Ledger::load(&machine.paths.ledger()).unwrap();
    assert_eq!(ledger.flags.len(), 2);
    assert_eq!(ledger.flags["FIntLimit"].before, None);

    let snap = Snapshot::read(&machine).unwrap();
    let again = plan_apply(&project, &snap, Options::default(), NOW).unwrap();
    assert!(!again.drift());
    assert!(!again.writes_anything());
    assert!(again.flags.iter().all(|r| r.action == Action::Unchanged));
    assert!(again.flags.iter().all(|r| r.owner == Some(Owner::RbxFlags)));
}

#[test]
fn foreign_keys_are_kept_in_place_and_listed() {
    let machine = FakeMachine::new();
    write_settings(&machine, "{\"FIntZed\": \"7\", \"DFFlagHand\": \"True\"}");
    let project = project("", &flag("FFlagMine", "true"));
    let (plan, _) = apply(&machine, &project, Options::default()).unwrap();
    assert_eq!(row(&plan, "FIntZed").action, Action::Keep);
    assert_eq!(row(&plan, "FIntZed").owner, Some(Owner::Foreign));
    let text = fs::read_to_string(&machine.paths.settings_file).unwrap();
    // The file's order is kept, the new key goes last, foreign values untouched.
    let zed = text.find("FIntZed").unwrap();
    let hand = text.find("DFFlagHand").unwrap();
    let mine = text.find("FFlagMine").unwrap();
    assert!(zed < hand && hand < mine, "{text}");
    assert_eq!(settings(&machine)["FIntZed"], json!("7"));
    // A backup of the file as it was.
    let backups: Vec<_> = fs::read_dir(machine.paths.backups()).unwrap().collect();
    assert_eq!(backups.len(), 1);
}

#[test]
fn foreign_remove_deletes_keys_nobody_declared() {
    let machine = FakeMachine::new();
    write_settings(&machine, "{\"FIntZed\": 7}");
    let project = project("foreign = \"remove\"", &flag("FFlagMine", "true"));
    let (plan, _) = apply(&machine, &project, Options::default()).unwrap();
    assert_eq!(row(&plan, "FIntZed").action, Action::Remove);
    assert_eq!(settings(&machine), json!({"FFlagMine": true}));
}

#[test]
fn a_string_form_already_in_the_file_counts_as_set() {
    let machine = FakeMachine::new();
    write_settings(&machine, "{\"FFlagMine\": \"True\"}");
    let project = project("", &flag("FFlagMine", "true"));
    let snap = Snapshot::read(&machine).unwrap();
    let plan = plan_apply(&project, &snap, Options::default(), NOW).unwrap();
    assert_eq!(row(&plan, "FFlagMine").action, Action::Unchanged);
    assert_eq!(row(&plan, "FFlagMine").owner, Some(Owner::Foreign));
    assert!(!plan.writes_anything());
}

#[test]
fn switching_projects_takes_back_what_the_first_wrote_and_restores_values() {
    let machine = FakeMachine::new();
    write_settings(&machine, "{\"FIntShared\": 2}");
    let a = project("", &(flag("FFlagOnlyA", "true") + &flag("FIntShared", "4")));
    apply(&machine, &a, Options::default()).unwrap();
    assert_eq!(
        settings(&machine),
        json!({"FIntShared": 4, "FFlagOnlyA": true})
    );

    let b = project("", &flag("FFlagOnlyB", "false"));
    let (plan, _) = apply(&machine, &b, Options::default()).unwrap();
    assert_eq!(row(&plan, "FFlagOnlyA").action, Action::Remove);
    assert_eq!(row(&plan, "FIntShared").action, Action::Restore);
    assert_eq!(row(&plan, "FFlagOnlyB").action, Action::Set);
    assert_eq!(
        settings(&machine),
        json!({"FIntShared": 2, "FFlagOnlyB": false})
    );
    let ledger = Ledger::load(&machine.paths.ledger()).unwrap();
    assert_eq!(ledger.flags.keys().collect::<Vec<_>>(), ["FFlagOnlyB"]);
}

#[test]
fn a_declared_flag_changed_by_hand_refuses_the_run_unless_forced() {
    let machine = FakeMachine::new();
    let p = project("", &(flag("FFlagMine", "true") + &flag("FIntOther", "1")));
    apply(&machine, &p, Options::default()).unwrap();
    write_settings(&machine, "{\"FFlagMine\": false, \"FIntOther\": 1}");
    let p2 = project("", &(flag("FFlagMine", "true") + &flag("FIntOther", "2")));

    let error = apply(&machine, &p2, Options::default()).unwrap_err();
    assert!(matches!(error, Error::HandEdited), "{error}");
    // Nothing written, FIntOther included.
    assert_eq!(
        settings(&machine),
        json!({"FFlagMine": false, "FIntOther": 1})
    );

    let snap = Snapshot::read(&machine).unwrap();
    let plan = plan_apply(&p2, &snap, Options::default(), NOW).unwrap();
    assert_eq!(row(&plan, "FFlagMine").action, Action::Conflict);
    assert_eq!(plan.refused, Some(Why::ChangedByHand));
    assert_eq!(plan.skipped[0].why, Why::ChangedByHand);

    let forced = Options {
        force: true,
        ..Options::default()
    };
    apply(&machine, &p2, forced).unwrap();
    assert_eq!(
        settings(&machine),
        json!({"FFlagMine": true, "FIntOther": 2})
    );
}

#[test]
fn an_undeclared_flag_changed_by_hand_is_released_and_left_alone() {
    let machine = FakeMachine::new();
    apply(
        &machine,
        &project("", &flag("FFlagMine", "true")),
        Options::default(),
    )
    .unwrap();
    write_settings(&machine, "{\"FFlagMine\": false}");
    let (plan, _) = apply(&machine, &project("", ""), Options::default()).unwrap();
    assert_eq!(row(&plan, "FFlagMine").action, Action::Release);
    assert_eq!(settings(&machine), json!({"FFlagMine": false}));
    assert!(Ledger::load(&machine.paths.ledger()).unwrap().is_empty());
}

#[test]
fn a_file_that_is_not_a_json_object_stops_everything() {
    let machine = FakeMachine::new();
    write_settings(&machine, "[1]");
    assert!(Snapshot::read(&machine).is_err());
    assert_eq!(
        fs::read_to_string(&machine.paths.settings_file).unwrap(),
        "[1]"
    );
}

#[test]
fn a_file_changed_after_the_plan_is_not_written_over() {
    let machine = FakeMachine::new();
    let p = project("", &flag("FFlagMine", "true"));
    let snap = Snapshot::read(&machine).unwrap();
    let plan = plan_apply(&p, &snap, Options::default(), NOW).unwrap();
    write_settings(&machine, "{\"FFlagHand\": true}");
    let stopped = execute(&plan, &machine, NOW).unwrap_err();
    assert!(matches!(stopped.error, Error::ChangedMeanwhile(_)));
    assert_eq!(stopped.done, Done::default());
    assert_eq!(settings(&machine), json!({"FFlagHand": true}));
}

#[test]
fn betas_are_written_with_a_reg_backup_and_recorded() {
    let machine = FakeMachine::new();
    with_betas(&machine);
    let p = project("", &beta("MVAlphaMode", true));
    let (plan, done) = apply(&machine, &p, Options::default()).unwrap();
    assert_eq!(plan.betas[0].action, Action::Set);
    assert!(done.wrote_betas);
    let reg = done
        .backups
        .iter()
        .find(|p| p.extension().is_some_and(|e| e == "reg"))
        .unwrap();
    assert_eq!(&fs::read(reg).unwrap()[..2], &[0xFF, 0xFE]);
    let written = Betas::from_registry(machine.betas.borrow().as_ref().unwrap()).unwrap();
    assert_eq!(written.enabled("MVAlphaMode"), Some(true));
    let ledger = Ledger::load(&machine.paths.ledger()).unwrap();
    assert_eq!(
        ledger.betas["MVAlphaMode"],
        OwnedBeta {
            enabled: true,
            before: false
        }
    );

    // Reset puts it back.
    let snap = Snapshot::read(&machine).unwrap();
    let reset = plan_reset(&snap, Options::default(), NOW).unwrap();
    assert_eq!(reset.betas[0].action, Action::Restore);
    execute(&reset, &machine, NOW).unwrap();
    let back = Betas::from_registry(machine.betas.borrow().as_ref().unwrap()).unwrap();
    assert_eq!(back.enabled("MVAlphaMode"), Some(false));
    assert!(Ledger::load(&machine.paths.ledger()).unwrap().is_empty());
}

#[test]
fn an_unknown_beta_or_no_beta_value_is_an_error() {
    let machine = FakeMachine::new();
    let p = project("", &beta("CreateAssetAsync", true));
    let snap = Snapshot::read(&machine).unwrap();
    let error = plan_apply(&p, &snap, Options::default(), NOW).unwrap_err();
    assert!(
        error.to_string().contains("BetaFeatureInformation"),
        "{error}"
    );

    with_betas(&machine);
    let snap = Snapshot::read(&machine).unwrap();
    let error = plan_apply(&p, &snap, Options::default(), NOW).unwrap_err();
    assert!(error.to_string().contains("CreateAssetAsync"), "{error}");
}

#[test]
fn a_running_studio_refuses_a_beta_change_and_writes_nothing() {
    let machine = FakeMachine::new();
    with_betas(&machine);
    machine.running.set(true);
    let p = project(
        "",
        &(flag("FFlagMine", "true") + &beta("MVAlphaMode", true)),
    );
    let error = apply(&machine, &p, Options::default()).unwrap_err();
    assert!(matches!(error, Error::StudioRunning), "{error}");
    assert!(!machine.paths.settings_file.exists());
    assert_eq!(machine.writes.get(), 0);

    let snap = Snapshot::read(&machine).unwrap();
    let plan = plan_apply(&p, &snap, Options::default(), NOW).unwrap();
    assert_eq!(plan.refused, Some(Why::StudioRunning));
    assert_eq!(plan.skipped[0].what, "beta MVAlphaMode");
}

#[test]
fn a_running_studio_with_skip_betas_writes_the_flags_alone() {
    let machine = FakeMachine::new();
    with_betas(&machine);
    machine.running.set(true);
    let p = project(
        "studio_running = \"skip-betas\"",
        &(flag("FFlagMine", "true") + &beta("MVAlphaMode", true)),
    );
    let (plan, done) = apply(&machine, &p, Options::default()).unwrap();
    assert!(done.wrote_flags && !done.wrote_betas);
    assert_eq!(plan.betas[0].action, Action::Skipped);
    assert_eq!(plan.skipped[0].why, Why::StudioRunning);
    assert!(plan.restart_needed);
    assert!(plan.drift(), "a skipped beta is still drift");
    assert_eq!(machine.writes.get(), 0);
    let ledger = Ledger::load(&machine.paths.ledger()).unwrap();
    assert!(ledger.betas.is_empty() && ledger.flags.contains_key("FFlagMine"));
}

#[test]
fn a_running_studio_does_not_block_flags_when_no_beta_changes() {
    let machine = FakeMachine::new();
    machine.running.set(true);
    let (plan, done) = apply(
        &machine,
        &project("", &flag("FFlagMine", "true")),
        Options::default(),
    )
    .unwrap();
    assert!(done.wrote_flags);
    assert!(plan.restart_needed);
}

#[test]
fn legacy_files_are_reported_or_removed_after_a_copy() {
    let machine = FakeMachine::new();
    let folder = machine.paths.versions_dir.join("version-0123456789abcdef");
    fs::create_dir_all(folder.join("ClientSettings")).unwrap();
    fs::write(folder.join("RobloxStudioBeta.exe"), b"").unwrap();
    let legacy = folder.join("ClientSettings/ClientAppSettings.json");
    fs::write(&legacy, b"{\"FFlagOld\": true}").unwrap();

    let (plan, _) = apply(&machine, &project("", ""), Options::default()).unwrap();
    assert_eq!(plan.legacy_files[0].action, Legacy::Report);
    assert!(
        !plan.drift(),
        "a reported legacy file is a warning, not drift"
    );
    let snap = Snapshot::read(&machine).unwrap();
    let remove = plan_apply(
        &project("legacy = \"remove\"", ""),
        &snap,
        Options::default(),
        NOW,
    );
    assert!(remove.unwrap().drift(), "one apply would delete is drift");
    assert!(legacy.exists());

    let (plan, done) = apply(
        &machine,
        &project("legacy = \"remove\"", ""),
        Options::default(),
    )
    .unwrap();
    assert_eq!(plan.legacy_files[0].action, Legacy::Remove);
    assert!(!legacy.exists());
    assert_eq!(done.removed_legacy, vec![legacy]);
    assert_eq!(fs::read(&done.backups[0]).unwrap(), b"{\"FFlagOld\": true}");
}

#[test]
fn reset_puts_every_owned_flag_back_and_keeps_foreign_ones() {
    let machine = FakeMachine::new();
    write_settings(&machine, "{\"FIntShared\": 2, \"FFlagHand\": true}");
    apply(
        &machine,
        &project("", &(flag("FIntShared", "4") + &flag("FFlagMine", "true"))),
        Options::default(),
    )
    .unwrap();
    let snap = Snapshot::read(&machine).unwrap();
    let plan = plan_reset(&snap, Options::default(), NOW).unwrap();
    assert!(
        plan.flags.iter().all(|r| r.name != "FFlagHand"),
        "foreign keys are not listed"
    );
    execute(&plan, &machine, NOW).unwrap();
    assert_eq!(
        settings(&machine),
        json!({"FIntShared": 2, "FFlagHand": true})
    );
    assert!(Ledger::load(&machine.paths.ledger()).unwrap().is_empty());
}

#[test]
fn the_plan_document_has_the_documented_fields() {
    let machine = FakeMachine::new();
    let snap = Snapshot::read(&machine).unwrap();
    let plan = plan_apply(
        &project("", &flag("FFlagMine", "true")),
        &snap,
        Options::default(),
        NOW,
    )
    .unwrap();
    let doc = serde_json::to_value(&plan).unwrap();
    for key in [
        "file",
        "read_by",
        "studio_running",
        "legacy_files",
        "duplicate_keys",
        "flags",
        "betas",
        "skipped",
        "refused",
        "restart_needed",
        "removes_file",
    ] {
        assert!(doc.get(key).is_some(), "{key} missing from {doc}");
    }
    assert_eq!(doc["read_by"], json!(["Roblox Studio"]));
    assert_eq!(
        doc["flags"][0],
        json!({
            "name": "FFlagMine",
            "before": null,
            "after": true,
            "action": "set",
            "declared": true,
            "owner": null,
            "reason": "test"
        })
    );
}

#[test]
fn a_run_stopped_after_the_flags_says_what_it_wrote() {
    let machine = FakeMachine::new();
    with_betas(&machine);
    write_settings(&machine, "{\"FFlagHand\": true}");
    machine.refuse_beta_write.set(true);
    let p = project(
        "",
        &(flag("FFlagMine", "true") + &beta("MVAlphaMode", true)),
    );
    let snap = Snapshot::read(&machine).unwrap();
    let plan = plan_apply(&p, &snap, Options::default(), NOW).unwrap();
    let stopped = execute(&plan, &machine, NOW).unwrap_err();

    assert!(
        matches!(stopped.error, Error::System(_)),
        "{}",
        stopped.error
    );
    assert!(stopped.done.wrote_flags);
    assert!(!stopped.done.wrote_betas);
    assert_eq!(
        settings(&machine),
        json!({"FFlagHand": true, "FFlagMine": true})
    );
    // The flags file's copy and the betas' copy, both kept before the failure.
    let kept: Vec<_> = stopped
        .done
        .backups
        .iter()
        .map(|p| p.extension().unwrap().to_owned())
        .collect();
    assert_eq!(kept, ["json", "reg"]);
    assert!(stopped.done.backups.iter().all(|p| p.exists()));
    // The ledger owns the flag written; the beta write is still recorded
    // as under way, and the next read finds it never landed.
    let ledger = Ledger::load(&machine.paths.ledger()).unwrap();
    assert!(ledger.flags.contains_key("FFlagMine"));
    assert!(ledger.pending_betas.is_some());
    let snap = Snapshot::read(&machine).unwrap();
    assert!(snap.settled_on_read && snap.ledger.betas.is_empty());
}

#[test]
fn a_run_cut_off_around_the_flags_write_leaves_the_right_owner() {
    let p = project("", &flag("FFlagMine", "true"));
    for landed in [true, false] {
        let machine = FakeMachine::new();
        write_settings(&machine, "{\"FFlagHand\": true}");
        let snap = Snapshot::read(&machine).unwrap();
        let plan = plan_apply(&p, &snap, Options::default(), NOW).unwrap();
        // What execute does up to the cut: the intent, then maybe the file.
        let w = &plan.writes;
        w.ledger_intent
            .as_ref()
            .unwrap()
            .save(&machine.paths.ledger())
            .unwrap();
        if landed {
            fs::write(
                &machine.paths.settings_file,
                w.settings.as_ref().unwrap().1.as_ref().unwrap(),
            )
            .unwrap();
        }

        let snap = Snapshot::read(&machine).unwrap();
        assert!(snap.settled_on_read);
        assert_eq!(snap.ledger.flags.contains_key("FFlagMine"), landed);
        // The read saved its answer: a check settles it as well as a write.
        let saved = Ledger::load(&machine.paths.ledger()).unwrap();
        assert!(!saved.is_pending());
        assert_eq!(saved.flags.contains_key("FFlagMine"), landed);
        let next = plan_apply(&p, &snap, Options::default(), NOW).unwrap();
        let mine = row(&next, "FFlagMine");
        if landed {
            assert_eq!(
                (mine.action, mine.owner),
                (Action::Unchanged, Some(Owner::RbxFlags))
            );
        } else {
            assert_eq!((mine.action, mine.owner), (Action::Set, None));
        }
        assert!(next.refused.is_none());
        execute(&next, &machine, NOW).unwrap();
        let ledger = Ledger::load(&machine.paths.ledger()).unwrap();
        assert!(!ledger.is_pending() && ledger.flags.contains_key("FFlagMine"));
    }
}

#[test]
fn a_write_keeps_the_flags_file_layout_and_reports_duplicate_keys() {
    let machine = FakeMachine::new();
    let text = "\u{FEFF}{\r\n    \"FFlagHand\": true,\r\n    \"FFlagHand\": false\r\n}\r\n";
    write_settings(&machine, text);
    let snap = Snapshot::read(&machine).unwrap();
    let plan = plan_apply(
        &project("", &flag("FIntMine", "4")),
        &snap,
        Options::default(),
        NOW,
    )
    .unwrap();
    assert_eq!(plan.duplicate_keys, ["FFlagHand"]);
    execute(&plan, &machine, NOW).unwrap();
    assert_eq!(
        fs::read_to_string(&machine.paths.settings_file).unwrap(),
        "\u{FEFF}{\r\n    \"FFlagHand\": false,\r\n    \"FIntMine\": 4\r\n}\r\n"
    );
}

#[test]
fn a_run_cut_off_around_the_beta_write_leaves_the_right_owner() {
    let p = project("", &beta("MVAlphaMode", true));
    for landed in [true, false] {
        let machine = FakeMachine::new();
        with_betas(&machine);
        let snap = Snapshot::read(&machine).unwrap();
        let plan = plan_apply(&p, &snap, Options::default(), NOW).unwrap();
        let w = &plan.writes;
        w.ledger_beta_intent
            .as_ref()
            .unwrap()
            .save(&machine.paths.ledger())
            .unwrap();
        if landed {
            *machine.betas.borrow_mut() = Some(w.betas.as_ref().unwrap().1.clone());
        }

        let snap = Snapshot::read(&machine).unwrap();
        assert!(snap.settled_on_read);
        assert_eq!(snap.ledger.betas.contains_key("MVAlphaMode"), landed);
        assert!(!Ledger::load(&machine.paths.ledger()).unwrap().is_pending());
        if landed {
            // Owned, so reset puts it back.
            let reset = plan_reset(&snap, Options::default(), NOW).unwrap();
            assert_eq!(reset.betas[0].action, Action::Restore);
        }
    }
}

#[test]
fn a_beta_write_read_back_different_is_reported_as_written() {
    let machine = FakeMachine::new();
    with_betas(&machine);
    machine.garble_beta_write.set(true);
    let snap = Snapshot::read(&machine).unwrap();
    let plan = plan_apply(
        &project("", &beta("MVAlphaMode", true)),
        &snap,
        Options::default(),
        NOW,
    )
    .unwrap();
    let stopped = execute(&plan, &machine, NOW).unwrap_err();
    assert!(
        matches!(stopped.error, Error::Betas(_)),
        "{}",
        stopped.error
    );
    assert!(stopped.done.wrote_betas);
    assert!(stopped.error.to_string().contains("reg import"));
    // The ledger owns the beta it wrote, with nothing left under way.
    let ledger = Ledger::load(&machine.paths.ledger()).unwrap();
    assert!(!ledger.is_pending());
    assert_eq!(
        ledger.betas["MVAlphaMode"],
        OwnedBeta {
            enabled: true,
            before: false
        }
    );
}

#[test]
fn reset_deletes_the_file_rbx_flags_created_once_it_is_empty() {
    let machine = FakeMachine::new();
    apply(
        &machine,
        &project("", &flag("FFlagMine", "true")),
        Options::default(),
    )
    .unwrap();
    assert!(Ledger::load(&machine.paths.ledger()).unwrap().created_file);

    let snap = Snapshot::read(&machine).unwrap();
    let reset = plan_reset(&snap, Options::default(), NOW).unwrap();
    assert!(reset.removes_file);
    let done = execute(&reset, &machine, NOW).unwrap();
    assert!(done.wrote_flags);
    assert!(
        !machine.paths.settings_file.exists(),
        "absent before, absent after"
    );
    assert_eq!(
        fs::read(&done.backups[0]).unwrap(),
        b"{\n  \"FFlagMine\": true\n}\n"
    );
    // The ledger stays, empty.
    assert!(Ledger::load(&machine.paths.ledger()).unwrap().is_empty());
}

#[test]
fn reset_keeps_a_created_file_that_holds_foreign_keys() {
    let machine = FakeMachine::new();
    apply(
        &machine,
        &project("", &flag("FFlagMine", "true")),
        Options::default(),
    )
    .unwrap();
    write_settings(&machine, "{\"FFlagMine\": true, \"FFlagHand\": true}");
    let snap = Snapshot::read(&machine).unwrap();
    let reset = plan_reset(&snap, Options::default(), NOW).unwrap();
    assert!(!reset.removes_file);
    execute(&reset, &machine, NOW).unwrap();
    assert_eq!(settings(&machine), json!({"FFlagHand": true}));
    assert!(Ledger::load(&machine.paths.ledger()).unwrap().is_empty());
}

#[test]
fn a_file_that_existed_before_is_never_deleted() {
    let machine = FakeMachine::new();
    write_settings(&machine, "{}");
    apply(
        &machine,
        &project("", &flag("FFlagMine", "true")),
        Options::default(),
    )
    .unwrap();
    let snap = Snapshot::read(&machine).unwrap();
    let reset = plan_reset(&snap, Options::default(), NOW).unwrap();
    assert!(!reset.removes_file);
    execute(&reset, &machine, NOW).unwrap();
    assert_eq!(settings(&machine), json!({}));
}

#[test]
fn a_cut_off_deletion_settles_on_the_file_being_gone() {
    let machine = FakeMachine::new();
    apply(
        &machine,
        &project("", &flag("FFlagMine", "true")),
        Options::default(),
    )
    .unwrap();
    let snap = Snapshot::read(&machine).unwrap();
    let reset = plan_reset(&snap, Options::default(), NOW).unwrap();
    reset
        .writes
        .ledger_intent
        .as_ref()
        .unwrap()
        .save(&machine.paths.ledger())
        .unwrap();
    fs::remove_file(&machine.paths.settings_file).unwrap();
    let snap = Snapshot::read(&machine).unwrap();
    assert!(snap.settled_on_read);
    assert!(snap.ledger.is_empty(), "{:?}", snap.ledger);
}
