"""Stage unmodified, pinned installed Python packages outside the source tree."""
from importlib.metadata import distribution
from pathlib import Path
import argparse
import shutil

PACKAGES = {"xlsxwriter": "3.2.9", "mdurl": "0.1.2", "mistune": "3.2.1"}
HERE = Path(__file__).resolve().parent


def prepare(dest, package):
    if package == "links":
        project = dest / package
        project.mkdir(parents=True, exist_ok=False)
        for name in ("mdurl", "xlsxwriter"):
            shutil.copytree(dest / name / name, project / name)
        for driver in (HERE / package).glob("*.py"):
            shutil.copyfile(driver, project / driver.name)
        return
    dist = distribution(package)
    if dist.version != PACKAGES[package]:
        raise SystemExit(f"Expected {package}=={PACKAGES[package]}, found {dist.version}")
    project = dest / package
    project.mkdir(parents=True, exist_ok=False)
    for item in dist.files or ():
        if item.parts[0] == package and item.suffix == ".py":
            path = project / item
        elif item.name.upper().startswith(("LICENSE", "COPYING")) and ".dist-info" in str(item):
            path = project / item.name
        else:
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(dist.locate_file(item), path)
    if not (project / package / "__init__.py").is_file():
        raise SystemExit(f"Missing source files for {package}")
    for driver in (HERE / package).glob("*.py"):
        shutil.copyfile(driver, project / driver.name)
    print(f"{package} {dist.version} -> {project}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--package", choices=PACKAGES)
    args = parser.parse_args()
    for name in ([args.package] if args.package else [*PACKAGES, "links"]):
        prepare(args.destination.resolve(), name)
