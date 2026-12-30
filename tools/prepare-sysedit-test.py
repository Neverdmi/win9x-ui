#!/usr/bin/env python3
"""Native SysEdit scratch Find dialog integration on isolated Xvfb."""
import importlib.util,os,pathlib,subprocess,sys,time
sys.dont_write_bytecode=True
helper=pathlib.Path(__file__).with_name("prepare-packager-test.py")
spec=importlib.util.spec_from_file_location("private_x11_test",helper)
module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module)

def test(src,binary):
    def go(d,name):
        proc=subprocess.Popen([binary,src],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True,env={**os.environ,"DISPLAY":name})
        try:
            d.wait("SysEdit - isolated scratch editor")
            d.click(130,12);d.click(130,38)
            d.wait("Find");d.type("beta")
            d.click(65,110);d.wait("Find",False)
            d.click(130,12);d.click(130,62)
            d.click(130,12);d.click(130,86)
            d.click(130,12);d.click(130,38)
            d.wait("Find");d.click(44,66)
            d.click(65,110);d.wait("Find",False)
            d.click(130,12);d.click(130,38)
            d.wait("Find");d.type("discard")
            d.click(268,110);d.wait("Find",False)
            d.click(130,12);d.click(130,62)
            time.sleep(.7)
        finally:
            proc.terminate();out,err=proc.communicate(timeout=5)
        print(out,err)
        assert "SYSEDIT_ORIGINAL_PROOF_OK" in out
        lines=[line for line in out.splitlines() if line.startswith("SYSEDIT_SELECTION")]
        expected=["6 10 alerts=0","11 15 alerts=0","6 10 alerts=0","11 15 alerts=0","11 15 alerts=0","11 15 alerts=1"]
        assert lines==["SYSEDIT_SELECTION "+s for s in expected],lines
        print("SYSEDIT_X11_FIND_NEXT_PREVIOUS_CASE_CANCEL_PASS")
    module.isolated(go)
if __name__=="__main__":
    if len(sys.argv)!=3:raise SystemExit("usage: prepare-sysedit-test.py SOURCE PRIVATE_BINARY")
    sys.dont_write_bytecode=True
    test(*sys.argv[1:])
