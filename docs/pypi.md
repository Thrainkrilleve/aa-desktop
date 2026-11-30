# Publishing aa-desktop-bridge

A bridge release is a tag `bridge-v<version>`, where `<version>` is `project.version` in `bridge/pyproject.toml`. `.github/workflows/publish.yml` runs the bridge tests, builds the sdist and wheel, checks them with twine, and uploads them to PyPI.

The upload uses [Trusted Publishing](https://docs.pypi.org/trusted-publishers/). GitHub signs the workflow run with OIDC. PyPI accepts that signature. The repository stores no PyPI token.

Desktop installers use a different tag (`v<version>`) and `.github/workflows/release.yml`. A `bridge-v*` tag does not build the desktop app.

## One-time setup

### 1. The GitHub environment

In this repository, create an environment named `pypi` (Settings → Environments). It holds no secrets and no variables. A required reviewer on that environment makes a publish wait until you approve the run.

### 2. The trusted publisher on pypi.org

If `aa-desktop-bridge` is not on PyPI yet, add a **pending publisher** for that name. If the project already exists, add a trusted publisher on the project. The form values are:

| Field | Value |
| --- | --- |
| Owner | `Thrainkrilleve` |
| Repository | `aa-desktop` |
| Workflow name | `publish.yml` |
| Environment name | `pypi` |

Leave the optional job name empty. The workflow filename is `publish.yml`, not a path.

## Cutting a release

1. Set `version` in `bridge/pyproject.toml`.
2. Tag that version and push the tag:

```bash
git tag bridge-v0.2.0
git push origin bridge-v0.2.0
```

The tag has to be `bridge-v` plus the version in `pyproject.toml`. `bridge-v0.2.0` publishes version `0.2.0`. Anything else fails before the upload.

A manual run (Actions → Publish bridge → Run workflow) has to be started from `main`. It builds and checks the package and does not upload while **dry run** is on. Turn off **dry run** only when the run should publish the version currently in `pyproject.toml`. That run creates `bridge-v<version>` on the `main` commit if the tag is missing. A tag that already points at a different commit is refused. The workflow token's tag push does not start a second publish.
