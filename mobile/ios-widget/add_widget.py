"""Adds the widget (lock screen, home screen, Live Activity) to the Xcode project that
`tauri ios init` makes, and turns on iPad. Run from CI: add_widget.py <gen/apple> <version>."""

import pathlib
import sys

import yaml

GROUP = "group.br.destino.downloader.mobile"
APP_ID = "br.destino.downloader.mobile"

gen = pathlib.Path(sys.argv[1])
version = sys.argv[2]
spec_path = gen / "project.yml"
spec = yaml.safe_load(spec_path.read_text())

targets = spec["targets"]
app_name = next(k for k, v in targets.items() if v.get("type") == "application")
app = targets[app_name]

base = app.setdefault("settings", {}).setdefault("base", {})
base["TARGETED_DEVICE_FAMILY"] = "1,2"  # iPhone and iPad
base["IPHONEOS_DEPLOYMENT_TARGET"] = "16.1"
# The engine has C++ inside (RAR support): link Apple's C++ library too.
flags = base.get("OTHER_LDFLAGS", "$(inherited)")
if isinstance(flags, list):
    flags = " ".join(flags)
if "-lc++" not in flags:
    base["OTHER_LDFLAGS"] = f"{flags} -lc++".strip()

ent = app.get("entitlements") or {"path": f"{app_name}/{app_name}.entitlements"}
ent.setdefault("properties", {})["com.apple.security.application-groups"] = [GROUP]
app["entitlements"] = ent

deps = app.setdefault("dependencies", [])
if not any(d.get("target") == "DestinoWidget" for d in deps):
    deps.append({"target": "DestinoWidget"})

targets["DestinoWidget"] = {
    "type": "app-extension",
    "platform": "iOS",
    "deploymentTarget": "16.1",
    "sources": [{"path": "../../../ios-widget/Sources"}],
    "info": {
        "path": "DestinoWidget/Info.plist",
        "properties": {
            "CFBundleDisplayName": "Destino",
            "CFBundleShortVersionString": version,
            "CFBundleVersion": version,
            "NSExtension": {"NSExtensionPointIdentifier": "com.apple.widgetkit-extension"},
        },
    },
    "entitlements": {
        "path": "DestinoWidget/DestinoWidget.entitlements",
        "properties": {"com.apple.security.application-groups": [GROUP]},
    },
    "settings": {
        "base": {
            "PRODUCT_BUNDLE_IDENTIFIER": f"{APP_ID}.widget",
            "PRODUCT_NAME": "DestinoWidget",
            "SWIFT_VERSION": "5.0",
            "TARGETED_DEVICE_FAMILY": "1,2",
            "IPHONEOS_DEPLOYMENT_TARGET": "16.1",
            "SKIP_INSTALL": "YES",
            "ARCHS": "arm64",
            "LD_RUNPATH_SEARCH_PATHS": "$(inherited) @executable_path/Frameworks @executable_path/../../Frameworks",
            "GENERATE_INFOPLIST_FILE": "NO",
        }
    },
}

opts = spec.setdefault("options", {})
opts.setdefault("deploymentTarget", {})["iOS"] = "16.1"

spec_path.write_text(yaml.safe_dump(spec, sort_keys=False, allow_unicode=True))
print(f"widget added to {app_name}")
