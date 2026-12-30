//! Native Linux tree host for original File Manager path comparator.
//! All path records are owned by this module, with stable parent pointers.
use super::{name_bytes, R};
use std::cmp::Ordering;
use std::ffi::c_int;
use std::fs;
use std::path::{Path, PathBuf};
const MAX_NODES: usize = 1024;
const MAX_SCAN: usize = 8192;
const MAX_DEPTH: u8 = 32;

#[repr(C)]
struct Node {
    parent: *const Node,
    depth: u8,
    name: [u8; 256],
}
const _: () = assert!(std::mem::offset_of!(Node, depth) == std::mem::size_of::<*const Node>());
const _: () = assert!(std::mem::offset_of!(Node, name) == std::mem::size_of::<*const Node>() + 1);
extern "C" {
    fn CompareNodes(a: *const Node, b: *const Node) -> c_int;
}

struct Entry {
    node: Box<Node>,
    parent: Option<usize>,
    path: PathBuf,
    loaded: bool,
    expanded: bool,
    children: Vec<usize>,
}
impl Entry {
    fn label(&self) -> String {
        String::from_utf8_lossy(self.node.name.split(|&b| b == 0).next().unwrap_or_default())
            .into_owned()
    }
}
pub struct Tree {
    nodes: Vec<Entry>,
    pub visible: Vec<usize>,
    pub selected: usize,
    pub offset: usize,
    pub limited: bool,
}
impl Tree {
    pub fn new(path: &Path) -> R<Self> {
        let mut t = Self {
            nodes: vec![],
            visible: vec![],
            selected: 0,
            offset: 0,
            limited: false,
        };
        let label = path.file_name().unwrap_or(path.as_os_str());
        t.push(None, path.to_path_buf(), &name_bytes(label))?;
        if let Err(e) = t.expand(0) {
            eprintln!("WINFILE_TREE_SCAN_ERROR {e}");
        }
        t.rebuild();
        Ok(t)
    }
    fn push(&mut self, parent: Option<usize>, path: PathBuf, name: &[u8]) -> R<usize> {
        if self.nodes.len() >= MAX_NODES || name.len() > 255 || name.contains(&0) {
            return Err("tree node bound".into());
        }
        let (p, depth) = match parent {
            Some(i) => (
                (&*self.nodes.get(i).ok_or("bad parent")?.node) as *const Node,
                self.nodes[i]
                    .node
                    .depth
                    .checked_add(1)
                    .ok_or("depth overflow")?,
            ),
            None => (std::ptr::null(), 0),
        };
        if depth > MAX_DEPTH {
            return Err("tree depth bound".into());
        }
        let mut raw = [0; 256];
        raw[..name.len()].copy_from_slice(name);
        let index = self.nodes.len();
        self.nodes.push(Entry {
            node: Box::new(Node {
                parent: p,
                depth,
                name: raw,
            }),
            parent,
            path,
            loaded: false,
            expanded: false,
            children: vec![],
        });
        if let Some(i) = parent {
            self.nodes[i].children.push(index);
        }
        Ok(index)
    }
    pub fn expand(&mut self, i: usize) -> R<()> {
        if i >= self.nodes.len() {
            return Err("invalid tree selection".into());
        }
        if !self.nodes[i].loaded {
            if self.nodes[i].node.depth >= MAX_DEPTH {
                self.limited = true;
                return Ok(());
            }
            let mut candidates = Vec::new();
            let remaining = MAX_NODES - self.nodes.len();
            for (n, e) in fs::read_dir(&self.nodes[i].path)?.enumerate() {
                if n >= MAX_SCAN || candidates.len() >= remaining {
                    self.limited = true;
                    break;
                }
                let e = e?;
                if e.file_type()?.is_dir() {
                    let name = name_bytes(&e.file_name());
                    if name.len() <= 255 && !name.contains(&0) {
                        candidates.push((e.path(), name));
                    }
                }
            }
            for (path, name) in candidates {
                self.push(Some(i), path, &name)?;
            }
            self.nodes[i].loaded = true;
        }
        self.nodes[i].expanded = true;
        self.rebuild();
        println!("WINFILE_TREE_EXPAND {}", self.nodes[i].path.display());
        Ok(())
    }
    pub fn collapse(&mut self, i: usize) {
        if let Some(n) = self.nodes.get_mut(i) {
            n.expanded = false;
            println!("WINFILE_TREE_COLLAPSE {}", n.path.display());
        }
        // Move to the collapsed ancestor if necessary.
        let mut p = self.selected;
        while let Some(parent) = self.nodes[p].parent {
            if parent == i {
                self.selected = i;
                break;
            }
            p = parent;
        }
        self.rebuild();
    }
    pub fn toggle(&mut self, i: usize) -> R<()> {
        if self.nodes.get(i).ok_or("bad tree node")?.expanded {
            self.collapse(i);
        } else {
            self.expand(i)?;
        }
        Ok(())
    }
    fn rebuild(&mut self) {
        // The original CompareNodes orders ancestors before descendants, and
        // compares complete paths using ComparePath from the same source.
        let mut ordered = Vec::new();
        for i in 0..self.nodes.len() {
            let mut p = self.nodes[i].parent;
            let mut visible = true;
            while let Some(parent) = p {
                if !self.nodes[parent].expanded {
                    visible = false;
                    break;
                }
                p = self.nodes[parent].parent;
            }
            if visible {
                ordered.push(i);
            }
        }
        ordered.sort_by(|a, b| {
            unsafe { CompareNodes(&*self.nodes[*a].node, &*self.nodes[*b].node) }.cmp(&0)
        });
        self.visible = ordered;
        self.offset = self.offset.min(self.visible.len().saturating_sub(1));
    }
    pub fn sync(&mut self, path: &Path) -> R<()> {
        if path == self.nodes[self.selected].path {
            return Ok(());
        }
        // Opening a visible list child should preserve the current tree root.
        if path.parent() == Some(self.nodes[self.selected].path.as_path())
            && !self.nodes[self.selected].loaded
        {
            if let Err(e) = self.expand(self.selected) {
                eprintln!("WINFILE_TREE_SCAN_ERROR {e}");
            }
        }
        if let Some(i) = self.nodes.iter().position(|n| n.path == path) {
            let mut p = self.nodes[i].parent;
            while let Some(parent) = p {
                self.nodes[parent].expanded = true;
                p = self.nodes[parent].parent;
            }
            self.selected = i;
            self.rebuild();
        } else {
            // A parent outside this root (or new directory not scanned yet)
            // becomes a new bounded root rather than recursing over all /.
            *self = Self::new(path)?;
        }
        Ok(())
    }
    pub fn path(&self, i: usize) -> Option<&Path> {
        self.nodes.get(i).map(|x| x.path.as_path())
    }
    pub fn row(&self, i: usize) -> Option<(u8, bool, bool, String)> {
        self.nodes.get(i).map(|n| {
            (
                n.node.depth,
                n.expanded,
                !n.loaded || !n.children.is_empty(),
                n.label(),
            )
        })
    }
    pub fn select(&mut self, i: usize) -> R<()> {
        if self.nodes.get(i).is_none() {
            return Err("tree selection outside model".into());
        }
        self.selected = i;
        Ok(())
    }
}

pub fn proof() -> R<()> {
    let mut t = Tree {
        nodes: vec![],
        visible: vec![],
        selected: 0,
        offset: 0,
        limited: false,
    };
    let root = t.push(None, PathBuf::from("/"), b"/")?;
    let z = t.push(Some(root), PathBuf::from("/z"), b"z")?;
    let a = t.push(Some(root), PathBuf::from("/a"), b"a")?;
    let az = t.push(Some(a), PathBuf::from("/a/z"), b"z")?;
    let aa = t.push(Some(a), PathBuf::from("/a/a"), b"a")?;
    let za = t.push(Some(z), PathBuf::from("/z/a"), b"a")?;
    t.nodes[root].expanded = true;
    t.nodes[a].expanded = true;
    t.nodes[z].expanded = true;
    t.rebuild();
    if t.visible != [root, a, aa, az, z, za] {
        return Err("original path ordering mismatch".into());
    }
    if unsafe { CompareNodes(&*t.nodes[a].node, &*t.nodes[a].node) }.cmp(&0) != Ordering::Equal {
        return Err("original self comparison mismatch".into());
    }
    t.collapse(a);
    if t.visible != [root, a, z, za] {
        return Err("tree collapse mismatch".into());
    }
    println!("WINFILE_ORIGINAL_TREE_PROOF_OK: ancestor/sibling/depth ordering");
    Ok(())
}
