---
template: home.html
hide:
  - navigation
  - toc
---

<div class="kj-hero" markdown>
<div class="kj-hero__main" markdown>

# rbx-forge tools

<p class="kj-hero__tagline">Command-line tools for Roblox developers, built from one repository. Each tool installs and runs on its own; pick the one for the job.</p>

[Install](#install){ .md-button .md-button--primary } [GitHub](https://github.com/rbx-forge/kaji){ .md-button }

</div>
<div class="kj-hero__image" markdown>

![](assets/logo.svg)

</div>
</div>

## Deploy and configure

<div class="grid cards kj-tools" markdown>

-   :material-rocket-launch-outline:{ .kj-tools__icon .kj-tools__icon--indigo }

    __[rbx-deploy](../tools/rbx-deploy/docs/index.md)__

    `rbx`: describe an experience in TOML files you commit, and make Roblox match them, env by env.

-   :material-key-variant:{ .kj-tools__icon .kj-tools__icon--indigo }

    __[rbx-apikey](../tools/rbx-apikey/docs/index.md)__

    Declare Open Cloud API keys in a file, keep Roblox in step with it, and find out why a key does not work.

-   :material-clipboard-check-outline:{ .kj-tools__icon .kj-tools__icon--indigo }

    __[rbx-questionnaire](../tools/rbx-questionnaire/docs/index.md)__

    Declare, review and submit an experience's content questionnaire, which decides its age rating.

</div>

## Operate

<div class="grid cards kj-tools" markdown>

-   :material-server-outline:{ .kj-tools__icon .kj-tools__icon--green }

    __[rbx-ops](../tools/rbx-ops/docs/index.md)__

    Operate a live experience: servers, players, data, messages, secrets and ad campaigns.

-   :material-storefront-outline:{ .kj-tools__icon .kj-tools__icon--green }

    __[rbx-observe](../tools/rbx-observe/docs/index.md)__

    Read the public storefront of an experience: passes, products, prices, badges and their asset ids.

</div>

## Assets

<div class="grid cards kj-tools" markdown>

-   :material-image-multiple-outline:{ .kj-tools__icon .kj-tools__icon--orange }

    __[rbx-assets](../tools/rbx-assets/docs/index.md)__

    Upload a game's images, sounds and models once per content, in moderated batches, and record their ids in a lock file.

-   :material-download-outline:{ .kj-tools__icon .kj-tools__icon--orange }

    __[rbx-download](../tools/rbx-download/docs/index.md)__

    Download assets by id: images, audio, meshes, models, animations, places and more.

-   :material-lock-open-variant-outline:{ .kj-tools__icon .kj-tools__icon--orange }

    __[rbx-grant](../tools/rbx-grant/docs/index.md)__

    Grant a universe permission to use assets by id, such as audio uploaded by another account.

</div>

## Studio and accounts

<div class="grid cards kj-tools" markdown>

-   :material-open-in-app:{ .kj-tools__icon .kj-tools__icon--teal }

    __[rbx-open](../tools/rbx-open/docs/index.md)__

    Open a place in Studio, or join it in the client, by name, id, file or template.

-   :material-account-switch-outline:{ .kj-tools__icon .kj-tools__icon--teal }

    __[rbx-account](../tools/rbx-account/docs/index.md)__

    Switch the account Studio, or the Player, is signed in as, without opening either.

-   :material-flag-outline:{ .kj-tools__icon .kj-tools__icon--teal }

    __[rbx-flags](../tools/rbx-flags/docs/index.md)__

    Set Roblox Studio's local fast flags and beta features from a file the project commits.

</div>

The library the tools share is [rbx-core](../tools/rbx-core/README.md). Not a tool: nothing to install.
{: .kj-library }

## Install

Each tool installs on its own, with [Rokit](https://github.com/rojo-rbx/rokit) or [mise](https://mise.jdx.dev): pick a tool's tab for its commands.

New to mise, or setting up a game's CI? See [Installation](installation.md), then [Authentication](authentication.md).

Every tool is built and released in this repository. Each release is also published in the tool's own repository, `rbx-forge/<tool>`, with the same archives: that is what both commands read.

=== "rbx-deploy"

    With Rokit:

    ```sh
    rokit add rbx-forge/rbx-deploy rbx
    ```

    With mise:

    ```sh
    mise use --pin github:rbx-forge/rbx-deploy
    ```

    The command is `rbx`.

=== "rbx-apikey"

    With Rokit:

    ```sh
    rokit add rbx-forge/rbx-apikey
    ```

    With mise:

    ```sh
    mise use --pin github:rbx-forge/rbx-apikey
    ```

=== "rbx-questionnaire"

    With Rokit:

    ```sh
    rokit add rbx-forge/rbx-questionnaire
    ```

    With mise:

    ```sh
    mise use --pin github:rbx-forge/rbx-questionnaire
    ```

=== "rbx-ops"

    With Rokit:

    ```sh
    rokit add rbx-forge/rbx-ops
    ```

    With mise:

    ```sh
    mise use --pin github:rbx-forge/rbx-ops
    ```

=== "rbx-observe"

    With Rokit:

    ```sh
    rokit add rbx-forge/rbx-observe
    ```

    With mise:

    ```sh
    mise use --pin github:rbx-forge/rbx-observe
    ```

=== "rbx-assets"

    With Rokit:

    ```sh
    rokit add rbx-forge/rbx-assets
    ```

    With mise:

    ```sh
    mise use --pin github:rbx-forge/rbx-assets
    ```

=== "rbx-download"

    With Rokit:

    ```sh
    rokit add rbx-forge/rbx-download
    ```

    With mise:

    ```sh
    mise use --pin github:rbx-forge/rbx-download
    ```

=== "rbx-grant"

    With Rokit:

    ```sh
    rokit add rbx-forge/rbx-grant
    ```

    With mise:

    ```sh
    mise use --pin github:rbx-forge/rbx-grant
    ```

=== "rbx-open"

    With Rokit:

    ```sh
    rokit add rbx-forge/rbx-open
    ```

    With mise:

    ```sh
    mise use --pin github:rbx-forge/rbx-open
    ```

=== "rbx-account"

    With Rokit:

    ```sh
    rokit add rbx-forge/rbx-account
    ```

    With mise:

    ```sh
    mise use --pin github:rbx-forge/rbx-account
    ```

=== "rbx-flags"

    With Rokit:

    ```sh
    rokit add rbx-forge/rbx-flags
    ```

    With mise:

    ```sh
    mise use --pin github:rbx-forge/rbx-flags
    ```

Each tool's page has the other ways to install it: a binary from its releases, or a build from source.

Source, issues and releases: [rbx-forge/kaji](https://github.com/rbx-forge/kaji).
