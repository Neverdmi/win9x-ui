#!/usr/bin/env python3
"""Exercise interrupted/resumed integrated builds without compiling the fixtures."""
import importlib.util
import shutil
import subprocess
import tempfile
from pathlib import Path

spec=importlib.util.spec_from_file_location("desktop",Path(__file__).with_name("local-desktop.py"))
desktop=importlib.util.module_from_spec(spec)
spec.loader.exec_module(desktop)


def main():
    with tempfile.TemporaryDirectory(prefix="winui-build-test-") as t:
        t=Path(t)
        repo=t/"repo"
        source=t/"source"
        out=t/"build"
        (repo/"src").mkdir(parents=True)
        (repo/"tools").mkdir()
        source.mkdir()
        for f in ("Cargo.toml","Cargo.lock","src/lib.rs","tools/prepare-one.py","tools/prepare-two.py"):
            (repo/f).write_text("fixture")
        (source/"source.c").write_text("fixture")
        desktop.REPO=repo
        desktop.COMPONENTS=[
            ("one","one",".","original-one","one.o",["one"]),
            ("two","two",".","original-two","two.o",["two"]),
            ("three",None,".","x11",None,["three"]),
        ]
        # Simulate the old builder's completed first program and the partial
        # second directory. Neither the old target nor the bin copy is deleted.
        (out/"bin").mkdir(parents=True)
        (out/"one/target/release").mkdir(parents=True)
        (out/"two").mkdir()
        for p in (out/"bin/one",out/"one/target/release/one"):
            shutil.copy2("/bin/true",p)
        calls=[]
        fail={"three"}
        def execute(args,env=None,plan=False):
            assert not plan
            if args[0]!="cargo":
                p=Path(args[-1])
                p.mkdir()
                (p/(Path(args[1]).stem.removeprefix("prepare-")+".o")).write_bytes(b"fixture")
                return
            b=args[args.index("--bin")+1]
            calls.append(b)
            assert args[1]=="rustc"
            assert Path(env["CARGO_TARGET_DIR"])==out/"cargo-target"
            assert "RUSTFLAGS" not in env and "CARGO_ENCODED_RUSTFLAGS" not in env
            if b in ("one","two"):assert args[-5:-3]==["--","-C"] and args[-3].startswith("link-arg=") and args[-2:]==["-C","link-arg=-lm"]
            else:assert "--" not in args
            if b in fail:raise subprocess.CalledProcessError(1,args)
            p=Path(env["CARGO_TARGET_DIR"])/"release"/b
            p.parent.mkdir(parents=True,exist_ok=True)
            shutil.copy2("/bin/true",p)
        desktop.execute=execute
        try:desktop.build(source,out,None,False,True)
        except subprocess.CalledProcessError:pass
        else:raise AssertionError("expected interrupted third build")
        assert calls==["two","three"],calls
        assert desktop.executable_hash(out/"bin/two")
        fail.clear()
        desktop.build(source,out,None,False,True)
        assert calls==["two","three","three"],calls
        desktop.build(source,out,None,False,True)
        assert calls==["two","three","three"],calls
        # Changed inputs must not reuse the previous results.
        (repo/"src/lib.rs").write_text("changed")
        desktop.build(source,out,None,False,True)
        assert calls[-3:]==["one","two","three"],calls
        # A damaged output must be rebuilt, not skipped.
        (out/"bin/two").write_bytes(b"broken")
        desktop.build(source,out,None,False,True)
        assert calls[-1]=="two",calls
        assert desktop.executable_hash(out/"bin/two")
        print("BUILD_RESUME_PASS legacy, interruption, reuse, changed inputs, damaged output, per-target linking")


if __name__=="__main__":
    main()