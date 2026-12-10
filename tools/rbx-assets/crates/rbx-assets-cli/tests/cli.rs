//! The binary, offline: config, plan, exit codes and the lock commands. What
//! is sent to Roblox is tested in the library, against a mock server.

use std::path::Path;

use assert_cmd::Command;

const KEY: &str = "test-key-never-printed-0123456789";

fn png(path: &Path, rgb: [u8; 3]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    image::RgbaImage::from_pixel(4, 4, image::Rgba([rgb[0], rgb[1], rgb[2], 255]))
        .save(path)
        .unwrap();
}

fn bin(dir: &Path) -> Command {
    let mut cmd = Command::cargo_bin("rbx-assets").unwrap();
    cmd.current_dir(dir)
        .env_remove("RBX_API_KEY")
        .env_remove("RBX_ASSETS_CREATOR")
        .env("NO_COLOR", "1");
    cmd
}

/// A project with two images, a source and a module.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    bin(dir.path()).arg("init").assert().success();
    let mut config = std::fs::read_to_string(dir.path().join("rbxassets.toml")).unwrap();
    config.push_str(
        "\n[creator]\ntype = \"group\"\nid = 1234567890\n\n\
         [sources.lab]\nname = \"Generated\"\nlicence = \"CC0-1.0\"\n\n\
         [inputs.art]\nkind = \"image\"\npath = \"art/*.png\"\nbleed = false\n\
         privacy = \"Default\"\nsource = \"lab\"\n\
         codegen = { output = \"src/Art.luau\", style = \"flat\", strip_extensions = true }\n",
    );
    // The template's commented [creator] stays a comment; this one is real.
    std::fs::write(dir.path().join("rbxassets.toml"), config).unwrap();
    png(&dir.path().join("art/red.png"), [200, 30, 30]);
    png(&dir.path().join("art/blue.png"), [30, 30, 200]);
    dir
}

fn hash_of(path: &Path) -> String {
    rbx_core::image::hash_bytes(&std::fs::read(path).unwrap())
}

fn write_lock(dir: &Path, lines: &[(String, u64, &str)]) {
    let mut text = String::from("version = 1\n\n[creators.owner]\n");
    for (hash, id, state) in lines {
        text.push_str(&format!(
            "\"{hash}\" = {{ id = {id}, kind = \"image\", bleed = false, moderation = \"{state}\", source = \"lab\" }}\n"
        ));
    }
    std::fs::write(dir.join("rbxassets.lock.toml"), text).unwrap();
}

#[test]
fn init_refuses_to_overwrite() {
    let dir = project();
    bin(dir.path()).arg("init").assert().failure();
    bin(dir.path()).args(["init", "--force"]).assert().success();
}

#[test]
fn the_dry_run_plans_every_new_file_and_sends_nothing() {
    let dir = project();
    let out = bin(dir.path())
        .args(["sync", "--dry-run", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let doc: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(doc["dry_run"], true);
    let items = doc["plan"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|i| i["action"] == "upload"), "{doc}");
    assert!(!dir.path().join("rbxassets.lock.toml").exists());
}

#[test]
fn sync_without_a_terminal_refuses_before_sending() {
    let dir = project();
    let assert = bin(dir.path())
        .args(["sync", "--json"])
        .env("RBX_API_KEY", KEY)
        .assert()
        .failure();
    let out = String::from_utf8_lossy(&assert.get_output().stdout).to_string();
    let err = String::from_utf8_lossy(&assert.get_output().stderr).to_string();
    assert!(out.contains("refusing to upload"), "{out}");
    assert!(!out.contains(KEY) && !err.contains(KEY));
}

#[test]
fn check_exits_2_until_everything_is_uploaded_and_generated() {
    let dir = project();
    bin(dir.path()).arg("check").assert().code(2);

    let red = hash_of(&dir.path().join("art/red.png"));
    let blue = hash_of(&dir.path().join("art/blue.png"));
    write_lock(
        dir.path(),
        &[
            (red.clone(), 11, "Approved"),
            (blue.clone(), 22, "Reviewing"),
        ],
    );
    bin(dir.path()).args(["codegen"]).assert().success();
    let module = std::fs::read_to_string(dir.path().join("src/Art.luau")).unwrap();
    assert!(
        module.contains("[\"red\"] = \"rbxassetid://11\""),
        "{module}"
    );
    // Still 2: one entry is not Approved.
    bin(dir.path()).arg("check").assert().code(2);

    write_lock(dir.path(), &[(red, 11, "Approved"), (blue, 22, "Approved")]);
    bin(dir.path()).arg("check").assert().success();
    bin(dir.path())
        .args(["codegen", "--check"])
        .assert()
        .success();

    // A module edited by hand is stale.
    std::fs::write(dir.path().join("src/Art.luau"), "return {}\n").unwrap();
    bin(dir.path())
        .args(["codegen", "--check"])
        .assert()
        .code(2);
}

#[test]
fn codegen_refuses_while_a_file_has_no_id() {
    let dir = project();
    bin(dir.path()).arg("codegen").assert().failure();
    assert!(!dir.path().join("src/Art.luau").exists());
}

#[test]
fn a_local_id_in_a_scanned_folder_fails_check() {
    let dir = project();
    let red = hash_of(&dir.path().join("art/red.png"));
    let blue = hash_of(&dir.path().join("art/blue.png"));
    write_lock(dir.path(), &[(red, 11, "Approved"), (blue, 22, "Approved")]);
    bin(dir.path()).arg("codegen").assert().success();
    std::fs::write(
        dir.path().join("src/Pasted.luau"),
        "return \"rbxasset://.rbx-assets-game/aaaa.png\"\n",
    )
    .unwrap();
    let out = bin(dir.path()).args(["check", "--json"]).assert().code(2);
    let doc: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(doc["local_ids"].as_array().unwrap().len(), 1, "{doc}");
}

#[test]
fn forget_drops_an_entry_by_path() {
    let dir = project();
    let red = hash_of(&dir.path().join("art/red.png"));
    write_lock(dir.path(), &[(red.clone(), 11, "Rejected")]);
    // A rejected content blocks the plan until it is forgotten.
    bin(dir.path())
        .args(["sync", "--dry-run"])
        .assert()
        .success();
    bin(dir.path())
        .args(["forget", "art/red.png"])
        .assert()
        .success();
    let lock = std::fs::read_to_string(dir.path().join("rbxassets.lock.toml")).unwrap();
    assert!(!lock.contains(&red));
    bin(dir.path())
        .args(["forget", "art/red.png"])
        .assert()
        .failure();
}

#[test]
fn import_asphalt_records_ids_by_content() {
    let dir = project();
    let red = hash_of(&dir.path().join("art/red.png"));
    std::fs::write(
        dir.path().join("asphalt.toml"),
        "[creator]\ntype = \"group\"\nid = 1234567890\n\n\
         [inputs.art]\npath = \"art/**/*.png\"\noutput_path = \"src\"\nbleed = false\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("asphalt.lock.toml"),
        format!("version = 2\n\n[inputs.art]\n\"{red}\" = {{ asset_id = 77 }}\n"),
    )
    .unwrap();
    bin(dir.path())
        .args(["import", "asphalt"])
        .assert()
        .success();
    let lock = std::fs::read_to_string(dir.path().join("rbxassets.lock.toml")).unwrap();
    assert!(lock.contains(&red) && lock.contains("id = 77"), "{lock}");
    // Imported, it is no longer planned for upload.
    let out = bin(dir.path())
        .args(["sync", "--dry-run", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let doc: serde_json::Value = serde_json::from_slice(&out).unwrap();
    let uploads = doc["plan"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["action"] == "upload")
        .count();
    assert_eq!(uploads, 1, "{doc}");
}

/// asphalt's `web` ids land in the input's `existing` table, codegen writes
/// them, and they never reach the lock. A key that is also a file is an
/// error naming both.
#[test]
fn web_ids_feed_codegen_only() {
    let dir = project();
    let red = hash_of(&dir.path().join("art/red.png"));
    let blue = hash_of(&dir.path().join("art/blue.png"));
    write_lock(dir.path(), &[(red, 11, "Approved"), (blue, 22, "Approved")]);
    std::fs::write(
        dir.path().join("asphalt.toml"),
        "[creator]\ntype = \"group\"\nid = 1234567890\n\n[codegen]\nstrip_extensions = true\n\n\
         [inputs.art]\npath = \"art/*.png\"\noutput_path = \"src\"\nbleed = false\n\n\
         [inputs.art.web]\n\"sfx/click.ogg\" = { id = 33 }\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("asphalt.lock.toml"), "version = 2\n").unwrap();
    bin(dir.path())
        .args(["import", "asphalt"])
        .assert()
        .success();
    let config = std::fs::read_to_string(dir.path().join("rbxassets.toml")).unwrap();
    assert!(config.contains("\"sfx/click\" = 33"), "{config}");
    let lock = std::fs::read_to_string(dir.path().join("rbxassets.lock.toml")).unwrap();
    assert!(!lock.contains("id = 33"), "{lock}");

    bin(dir.path()).arg("codegen").assert().success();
    let module = std::fs::read_to_string(dir.path().join("src/Art.luau")).unwrap();
    assert!(
        module.contains("[\"sfx/click\"] = \"rbxassetid://33\""),
        "{module}"
    );
    // Not uploaded here, so taken as approved: check is clean.
    bin(dir.path()).arg("check").assert().success();

    let clash = config.replace("\"sfx/click\" = 33", "red = 44");
    std::fs::write(dir.path().join("rbxassets.toml"), clash).unwrap();
    let out = bin(dir.path()).arg("codegen").assert().failure();
    let stderr = String::from_utf8_lossy(&out.get_output().stderr).to_string();
    assert!(
        stderr.contains("`red.png`") && stderr.contains("existing id 44"),
        "{stderr}"
    );
}

/// A `web` key a file also gives is skipped at import and reported, as
/// asphalt lets the file win, so codegen still runs.
#[test]
fn a_web_key_shadowed_by_a_file_is_skipped_at_import() {
    let dir = project();
    let red = hash_of(&dir.path().join("art/red.png"));
    let blue = hash_of(&dir.path().join("art/blue.png"));
    write_lock(dir.path(), &[(red, 11, "Approved"), (blue, 22, "Approved")]);
    std::fs::write(
        dir.path().join("asphalt.toml"),
        "[codegen]\nstrip_extensions = true\n\n\
         [inputs.art]\npath = \"art/*.png\"\noutput_path = \"src\"\nbleed = false\n\n\
         [inputs.art.web]\n\"red.png\" = { id = 55 }\n\"sfx/click.ogg\" = { id = 33 }\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("asphalt.lock.toml"), "version = 2\n").unwrap();
    let out = bin(dir.path())
        .args(["import", "asphalt"])
        .assert()
        .success();
    let stdout = String::from_utf8_lossy(&out.get_output().stdout).to_string();
    assert!(
        stdout.contains("id 55") && stdout.contains("art/red.png"),
        "{stdout}"
    );
    let config = std::fs::read_to_string(dir.path().join("rbxassets.toml")).unwrap();
    assert!(config.contains("\"sfx/click\" = 33"), "{config}");
    // `= 55`, not `55`: the project lives in a temporary folder whose
    // random name `init` writes into the config, and may hold "55".
    assert!(!config.contains("= 55"), "{config}");
    bin(dir.path()).arg("codegen").assert().success();
}

/// The local target copies every file, writes local ids, and `check`
/// refuses them. A narrowed local run is refused before it deletes the
/// copies outside its selection.
#[test]
fn the_local_target_copies_everything_and_check_refuses_it() {
    let dir = project();
    let content = tempfile::tempdir().unwrap();
    let content_dir = content.path().to_str().unwrap();
    bin(dir.path())
        .args(["sync", "--target", "local", "--content-dir", content_dir])
        .assert()
        .success();
    let folder = std::fs::read_dir(content.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(".rbx-assets-")
        })
        .unwrap();
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
    let module = std::fs::read_to_string(dir.path().join("src/Art.luau")).unwrap();
    assert!(module.contains("rbxasset://.rbx-assets-"), "{module}");
    bin(dir.path()).arg("check").assert().code(2);

    bin(dir.path())
        .args([
            "sync",
            "--target",
            "local",
            "--only",
            "art/red.png",
            "--content-dir",
            content_dir,
        ])
        .assert()
        .failure();
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
}

/// A narrowed sync writes the modules it completes and leaves the others,
/// instead of failing on files outside its selection.
#[test]
fn a_narrowed_sync_writes_only_the_modules_it_completes() {
    let dir = project();
    let mut config = std::fs::read_to_string(dir.path().join("rbxassets.toml")).unwrap();
    config.push_str(
        "\n[inputs.more]\nkind = \"image\"\npath = \"more/*.png\"\nbleed = false\n\
         privacy = \"Default\"\nsource = \"lab\"\n\
         codegen = { output = \"src/More.luau\", style = \"flat\", strip_extensions = true }\n",
    );
    std::fs::write(dir.path().join("rbxassets.toml"), config).unwrap();
    png(&dir.path().join("more/green.png"), [30, 200, 30]);
    let red = hash_of(&dir.path().join("art/red.png"));
    let blue = hash_of(&dir.path().join("art/blue.png"));
    write_lock(dir.path(), &[(red, 11, "Approved"), (blue, 22, "Approved")]);

    bin(dir.path())
        .args(["sync", "--only", "art"])
        .assert()
        .success();
    assert!(dir.path().join("src/Art.luau").exists());
    assert!(!dir.path().join("src/More.luau").exists());
    // Without --only, the file with no id is still an error.
    bin(dir.path()).arg("codegen").assert().failure();
}

#[test]
fn help_does_not_show_the_key() {
    let dir = tempfile::tempdir().unwrap();
    let out = bin(dir.path())
        .env("RBX_API_KEY", KEY)
        .args(["sync", "--help"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    assert!(!String::from_utf8_lossy(&out).contains(KEY));
}

fn planned_paths(doc: &serde_json::Value) -> Vec<String> {
    let mut paths: Vec<String> = doc["plan"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|i| i["paths"].as_array().unwrap().clone())
        .map(|p| p.as_str().unwrap().to_string())
        .collect();
    paths.sort();
    paths
}

/// `sync --dry-run --json` with extra arguments (and stdin), parsed.
fn dry_run(dir: &Path, args: &[&str], stdin: &str) -> serde_json::Value {
    let out = bin(dir)
        .args(["sync", "--dry-run", "--json"])
        .args(args)
        .write_stdin(stdin)
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    serde_json::from_slice(&out).unwrap()
}

fn refusal(cmd: &mut Command) -> String {
    let out = cmd.assert().failure().get_output().clone();
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn a_creator_with_id_zero_from_the_variable_is_refused_in_a_dry_run() {
    let dir = project();
    for value in ["group:0", "user:0"] {
        let text = refusal(
            bin(dir.path())
                .args(["sync", "--dry-run"])
                .env("RBX_ASSETS_CREATOR", value),
        );
        assert!(text.contains(&format!("`{value}`")), "{text}");
        assert!(text.contains("$RBX_ASSETS_CREATOR"), "{text}");
    }
}

#[test]
fn a_creator_with_id_zero_from_the_config_is_refused_in_a_dry_run() {
    let dir = project();
    let path = dir.path().join("rbxassets.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, config.replace("id = 1234567890", "id = 0")).unwrap();
    let text = refusal(bin(dir.path()).args(["sync", "--dry-run"]));
    assert!(text.contains("`group:0`"), "{text}");
    assert!(text.contains("[creator] in rbxassets.toml"), "{text}");
    assert!(!dir.path().join("rbxassets.lock.toml").exists());
}

#[test]
fn a_creator_with_id_zero_from_the_places_file_is_refused_in_a_dry_run() {
    let dir = project();
    std::fs::write(
        dir.path().join("rbxplace.toml"),
        "[owner]\ntype = \"user\"\nid = 0\n\n[dev]\nuniverse_id = 1\n",
    )
    .unwrap();
    let text = refusal(bin(dir.path()).args(["sync", "--dry-run", "--env", "dev"]));
    assert!(text.contains("`user:0`"), "{text}");
    assert!(text.contains("rbxplace.toml"), "{text}");
    // Under --json the stop is still one document, with the error.
    let text = refusal(bin(dir.path()).args(["sync", "--dry-run", "--json", "--env", "dev"]));
    assert!(text.contains("\"error\""), "{text}");
}

#[test]
fn only_from_reads_a_file_and_ignores_blank_lines_and_comments() {
    let dir = project();
    std::fs::write(
        dir.path().join("list.txt"),
        "# the red one\r\n\r\n  art/red.png  \r\n\r\n# art/blue.png\r\n",
    )
    .unwrap();
    let doc = dry_run(dir.path(), &["--only-from", "list.txt"], "");
    assert_eq!(planned_paths(&doc), ["art/red.png"]);
    assert!(doc["plan"]["warnings"].as_array().unwrap().is_empty());
}

#[test]
fn only_from_dash_reads_stdin() {
    let dir = project();
    let doc = dry_run(dir.path(), &["--only-from", "-"], "art/blue.png\n");
    assert_eq!(planned_paths(&doc), ["art/blue.png"]);
}

#[test]
fn only_from_adds_to_only() {
    let dir = project();
    let mut config = std::fs::read_to_string(dir.path().join("rbxassets.toml")).unwrap();
    config.push_str(
        "\n[inputs.more]\nkind = \"image\"\npath = \"more/*.png\"\nbleed = false\n\
         privacy = \"Default\"\nsource = \"lab\"\n",
    );
    std::fs::write(dir.path().join("rbxassets.toml"), config).unwrap();
    png(&dir.path().join("more/green.png"), [30, 200, 30]);
    std::fs::write(dir.path().join("list.txt"), "art/red.png\n").unwrap();
    let doc = dry_run(
        dir.path(),
        &["--only", "more", "--only-from", "list.txt"],
        "",
    );
    assert_eq!(planned_paths(&doc), ["art/red.png", "more/green.png"]);
}

#[test]
fn only_from_a_path_matching_nothing_warns_as_only_does() {
    let dir = project();
    std::fs::write(dir.path().join("list.txt"), "art/red.png\nart/nope.png\n").unwrap();
    let from = dry_run(dir.path(), &["--only-from", "list.txt"], "");
    let only = dry_run(
        dir.path(),
        &["--only", "art/red.png", "--only", "art/nope.png"],
        "",
    );
    assert_eq!(planned_paths(&from), ["art/red.png"]);
    assert_eq!(from["plan"]["warnings"], only["plan"]["warnings"]);
    assert!(
        from["plan"]["warnings"][0]
            .as_str()
            .unwrap()
            .contains("art/nope.png"),
        "{from}"
    );
}

#[test]
fn only_from_refuses_an_unreadable_file_and_an_empty_list() {
    let dir = project();
    let text = refusal(bin(dir.path()).args(["sync", "--dry-run", "--only-from", "absent.txt"]));
    assert!(text.contains("absent.txt"), "{text}");
    // A list with nothing in it must not widen into every file.
    std::fs::write(dir.path().join("empty.txt"), "# nothing\n\n").unwrap();
    let text = refusal(bin(dir.path()).args(["sync", "--dry-run", "--only-from", "empty.txt"]));
    assert!(text.contains("lists no path"), "{text}");
    // Neither does it apply to the local target, nor to a saved plan.
    bin(dir.path())
        .args(["sync", "--target", "local", "--only-from", "empty.txt"])
        .assert()
        .failure();
    bin(dir.path())
        .args(["sync", "--plan", "p.json", "--only-from", "empty.txt"])
        .assert()
        .failure();
}

/// A Roblox model file of one Model holding one Part, in XML.
const MODEL_XML: &str = r#"<roblox version="4">
  <Item class="Model" referent="RBX0">
    <Properties><string name="Name">Crate</string></Properties>
    <Item class="Part" referent="RBX1">
      <Properties><string name="Name">Part</string></Properties>
    </Item>
  </Item>
</roblox>"#;

/// `project()` plus a model input with its own module.
fn project_with_a_model() -> tempfile::TempDir {
    let dir = project();
    let mut config = std::fs::read_to_string(dir.path().join("rbxassets.toml")).unwrap();
    config.push_str(
        "\n[inputs.models]\nkind = \"model\"\npath = \"models/*.rbxmx\"\nprivacy = \"Default\"\n\
         source = \"lab\"\n\
         codegen = { output = \"src/Models.luau\", style = \"flat\", strip_extensions = true }\n",
    );
    std::fs::write(dir.path().join("rbxassets.toml"), config).unwrap();
    std::fs::create_dir_all(dir.path().join("models")).unwrap();
    std::fs::write(dir.path().join("models/crate.rbxmx"), MODEL_XML).unwrap();
    dir
}

/// Every content of `project_with_a_model()` in the lock: the images as
/// `write_lock` writes them, the model as kind `model` with no recipe.
fn lock_everything(dir: &Path, model_id: u64) {
    let red = hash_of(&dir.join("art/red.png"));
    let blue = hash_of(&dir.join("art/blue.png"));
    write_lock(dir, &[(red, 11, "Approved"), (blue, 22, "Approved")]);
    let model = hash_of(&dir.join("models/crate.rbxmx"));
    let mut lock = std::fs::read_to_string(dir.join("rbxassets.lock.toml")).unwrap();
    lock.push_str(&format!(
        "\"{model}\" = {{ id = {model_id}, kind = \"model\", moderation = \"Approved\", source = \"lab\" }}\n"
    ));
    std::fs::write(dir.join("rbxassets.lock.toml"), lock).unwrap();
}

#[test]
fn a_model_is_planned_generated_and_checked_like_the_other_kinds() {
    let dir = project_with_a_model();
    let doc = dry_run(dir.path(), &["--only", "models"], "");
    let items = doc["plan"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{doc}");
    assert_eq!(items[0]["kind"], "model");
    assert_eq!(items[0]["action"], "upload");
    assert_eq!(items[0]["names"]["display_name"], "Asset");
    bin(dir.path()).arg("check").assert().code(2);

    lock_everything(dir.path(), 33);
    bin(dir.path()).arg("codegen").assert().success();
    let module = std::fs::read_to_string(dir.path().join("src/Models.luau")).unwrap();
    assert!(
        module.contains("[\"crate\"] = \"rbxassetid://33\""),
        "{module}"
    );
    bin(dir.path()).arg("check").assert().success();
    let lock = std::fs::read_to_string(dir.path().join("rbxassets.lock.toml")).unwrap();
    assert!(lock.contains("kind = \"model\""), "{lock}");
}

#[test]
fn bleed_on_a_model_input_is_refused_like_on_audio() {
    let dir = project_with_a_model();
    let config = std::fs::read_to_string(dir.path().join("rbxassets.toml")).unwrap();
    let config = config.replace(
        "kind = \"model\"\npath = \"models/*.rbxmx\"\n",
        "kind = \"model\"\npath = \"models/*.rbxmx\"\nbleed = false\n",
    );
    std::fs::write(dir.path().join("rbxassets.toml"), config).unwrap();
    let text = refusal(bin(dir.path()).args(["sync", "--dry-run"]));
    assert!(
        text.contains("`bleed` does not apply to model files"),
        "{text}"
    );
}

/// Studio loads a model by asset id only: a local run refuses a model with
/// no cloud id, and keeps the cloud id of one uploaded before while the
/// images get local copies.
#[test]
fn the_local_target_keeps_a_model_cloud_id_and_refuses_a_new_model() {
    let dir = project_with_a_model();
    let content = tempfile::tempdir().unwrap();
    let content_dir = content.path().to_str().unwrap();
    let text =
        refusal(bin(dir.path()).args(["sync", "--target", "local", "--content-dir", content_dir]));
    assert!(text.contains("blocked"), "{text}");
    let doc = dry_run(dir.path(), &["--target", "local"], "");
    let model = doc["plan"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["kind"] == "model")
        .unwrap()
        .clone();
    assert_eq!(model["action"], "blocked", "{model}");
    assert!(
        model["why"]
            .as_str()
            .unwrap()
            .contains("model files cannot be used from Studio's content folder"),
        "{model}"
    );

    // Uploaded before: the local run goes through and the module keeps it.
    let model_hash = hash_of(&dir.path().join("models/crate.rbxmx"));
    std::fs::write(
        dir.path().join("rbxassets.lock.toml"),
        format!(
            "version = 1\n\n[creators.owner]\n\"{model_hash}\" = {{ id = 33, kind = \"model\", \
             moderation = \"Approved\", source = \"lab\" }}\n"
        ),
    )
    .unwrap();
    bin(dir.path())
        .args(["sync", "--target", "local", "--content-dir", content_dir])
        .assert()
        .success();
    let module = std::fs::read_to_string(dir.path().join("src/Models.luau")).unwrap();
    assert!(module.contains("\"rbxassetid://33\""), "{module}");
    let copied: usize = std::fs::read_dir(content.path())
        .unwrap()
        .map(|e| std::fs::read_dir(e.unwrap().path()).unwrap().count())
        .sum();
    assert_eq!(copied, 2, "only the two images are copied");
}

#[test]
fn import_asphalt_records_a_model() {
    let dir = project_with_a_model();
    let model = hash_of(&dir.path().join("models/crate.rbxmx"));
    std::fs::write(
        dir.path().join("asphalt.toml"),
        "[creator]\ntype = \"group\"\nid = 1234567890\n\n\
         [inputs.models]\npath = \"models/*.rbxmx\"\noutput_path = \"src\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("asphalt.lock.toml"),
        format!("version = 2\n\n[inputs.models]\n\"{model}\" = {{ asset_id = 88 }}\n"),
    )
    .unwrap();
    bin(dir.path())
        .args(["import", "asphalt"])
        .assert()
        .success();
    let lock = std::fs::read_to_string(dir.path().join("rbxassets.lock.toml")).unwrap();
    let line = lock.lines().find(|l| l.contains(&model)).unwrap();
    assert!(
        line.contains("id = 88") && line.contains("kind = \"model\"") && !line.contains("bleed"),
        "{lock}"
    );
}
