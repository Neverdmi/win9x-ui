#!/usr/bin/env python3
"""Cargo-internal build helper: generate isolated, unchanged original objects."""
import importlib.util
import pathlib
import shutil
import subprocess
import sys
import tempfile

REPO=pathlib.Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location("local_desktop", REPO/"tools/local-desktop.py")
desktop=importlib.util.module_from_spec(spec)
spec.loader.exec_module(desktop)


def main():
    if len(sys.argv)!=3:
        raise SystemExit("prepare-cargo.py SOURCE OUT_DIR")
    source,out=(pathlib.Path(p).resolve() for p in sys.argv[1:])
    if not (source/"core/shell/progman/PROGMAN.H").is_file():
        raise SystemExit(f"original Windows source tree is missing: {source}")
    # Preparation scripts insist that locally-derived intermediate C and
    # object outputs are outside Git; keep scratch there, copy only objects
    # to Cargo's ignored OUT_DIR. Never alter source or preexisting directories.
    objects=out/"legacy-objects"
    objects.mkdir(parents=True,exist_ok=True)
    manifest=[]
    with tempfile.TemporaryDirectory(prefix="win31-cargo-native-") as name:
        private=pathlib.Path(name).resolve()
        for key,prepare,relative,feature,obj,bins in desktop.COMPONENTS:
            if prepare is None:
                continue
            if not obj:
                raise RuntimeError(f"missing object declaration: {key}")
            cmd=[sys.executable,str(REPO/"tools"/f"prepare-{prepare}.py"),
                 str(source/relative),str(private/key)]
            result=subprocess.run(cmd,capture_output=True,text=True)
            if result.returncode:
                raise SystemExit(f"{key}: original object preparation failed\n{result.stdout}\n{result.stderr}")
            built=private/key/obj
            if not built.is_file():
                raise SystemExit(f"{key}: native object not produced")
            filename=key+"-"+obj
            shutil.copy2(built,objects/filename)
            manifest.extend(f"{binary}\t{filename}" for binary in bins)
    print("\n".join(manifest))

if __name__=="__main__":
    main()