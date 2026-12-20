//! Reentrant iterators. Never hold a RefCell borrow across next(), key
//! extraction or equality. Each operation can call back into the same cursor.
use super::*;
use std::{collections::VecDeque, rc::Weak};

// One graph node owns the source and each history entry. Sharing this node
// through a V lets the cycle collector count its incoming edges exactly once.
#[derive(Clone)]
pub struct History {
    source: V,
    items: VecDeque<V>,
    start: usize,
    readers: Vec<Weak<Cell<usize>>>,
    running: bool,
}
impl History {
    pub(super) fn visit(&self, f: &mut impl FnMut(&V)) {
        f(&self.source);
        self.items.iter().for_each(f)
    }
    fn trim(&mut self) {
        let end = self.start + self.items.len();
        let mut first = end;
        self.readers.retain(|r| {
            if let Some(pos) = r.upgrade() {
                first = first.min(pos.get());
                true
            } else {
                false
            }
        });
        self.items.drain(..first - self.start);
        self.start = first;
    }
}

fn change<T>(obj: &V, update: impl FnOnce(&mut Tool) -> T) -> T {
    let Some(Obj::Iter(cell)) = obj.obj() else {
        unreachable!("internal iterator")
    };
    let mut state = cell.borrow_mut();
    let I::Tool(data) = &mut *state else {
        unreachable!("shared cursor")
    };
    update(data)
}
fn history<T>(hub: &V, update: impl FnOnce(&mut History) -> T) -> T {
    change(hub, |tool| {
        let Buffer(data) = tool else { unreachable!() };
        update(data)
    })
}

impl Vm {
    pub fn tee(&mut self, args: &[V], kw: &Kw) -> Py {
        arity("tee", args, 1, 2)?;
        no_kw("tee", kw)?;
        let n = args.get(1).map(|v| self.index(v)).transpose()?.unwrap_or(2);
        if n < 0 {
            return Err(value_error("n must be >= 0"));
        }
        let mut result = Vec::new();
        if n > 0 {
            result.py_reserve_exact(n as usize).map_err(|_| memory())?;
            let it = self.iter(&args[0])?;
            let first = self.tee_copy(&it)?;
            result.push(first);
            for _ in 1..n {
                result.push(self.tee_copy(&result[0])?)
            }
        }
        Ok(V::tuple(result))
    }
    pub fn tee_copy(&self, it: &V) -> Py {
        let (hub, start) = if matches!(it.obj(),Some(Obj::Iter(cell)) if cell.kind=="_tee") {
            change(it, |t| {
                let Tee { hub, pos } = t else { unreachable!() };
                (hub.clone(), pos.get())
            })
        } else {
            let h = History {
                source: it.clone(),
                items: VecDeque::new(),
                start: 0,
                readers: vec![],
                running: false,
            };
            (Buffer(h).cursor(), 0)
        };
        let pos = Rc::new(Cell::new(start));
        history(&hub, |h| {
            h.readers.try_reserve(1).map_err(|_| memory())?;
            h.readers.push(Rc::downgrade(&pos));
            Ok::<(), V>(())
        })?;
        Ok(Tee { hub, pos }.cursor())
    }
    fn tee_next(&mut self, hub: V, pos: Rc<Cell<usize>>) -> Py<Option<V>> {
        let index = pos.get();
        let source = history(&hub, |h| {
            if index < h.start + h.items.len() {
                return Ok(None);
            }
            if h.running {
                return Err(err("RuntimeError", "cannot re-enter the tee iterator"));
            }
            h.items.try_reserve(1).map_err(|_| memory())?;
            h.running = true;
            Ok(Some(h.source.clone()))
        })?;
        if let Some(source) = source {
            let next = self.next(&source);
            history(&hub, |h| h.running = false);
            let Some(v) = next? else { return Ok(None) };
            history(&hub, |h| h.items.push_back(v))
        }
        Ok(Some(history(&hub, |h| {
            let v = h.items[index - h.start].clone();
            pos.set(index + 1);
            // Amortize finding the oldest live reader. A slow or abandoned
            // reader never makes consumption quadratic in the backlog.
            if (index + 1).is_multiple_of(64) {
                h.trim()
            }
            v
        })))
    }
    pub(in crate::iter) fn shared_step(&mut self, it: &V, cell: &IterCell) -> Py<Option<V>> {
        let saved = cell.borrow().clone();
        let I::Tool(tool) = saved else {
            return Ok(None);
        };
        match *tool {
            Tee { hub, pos } => self.tee_next(hub, pos),
            Pair { source, previous } => {
                if source.is_none() {
                    return Ok(None);
                }
                let prev = match previous {
                    Some(v) => v,
                    None => {
                        let result = self.next(&source);
                        let ready = change(it, |t| {
                            let Pair { previous, source } = t else {
                                unreachable!()
                            };
                            if let Ok(Some(v)) = &result
                                && !source.is_none()
                            {
                                *previous = Some(v.clone());
                                true
                            } else {
                                *source = V::NONE;
                                *previous = None;
                                false
                            }
                        });
                        if !ready {
                            result?;
                            return Ok(None);
                        }
                        result?.unwrap()
                    }
                };
                let result = self.next(&source);
                change(it, |t| {
                    let Pair { previous, source } = t else {
                        unreachable!()
                    };
                    if let Ok(Some(v)) = &result {
                        *previous = Some(v.clone())
                    } else {
                        *source = V::NONE;
                        *previous = None
                    }
                });
                Ok(result?.map(|v| V::tuple(vec![prev, v])))
            }
            By { .. } => self.group_outer(it),
            Group { parent, generation } => self.group_inner(&parent, generation),
            _ => Ok(None),
        }
    }
    fn group_read(&mut self, parent: &V) -> Py<bool> {
        let (source, func) = change(parent, |t| {
            let By { source, func, .. } = t else {
                unreachable!()
            };
            (source.clone(), func.clone())
        });
        let Some(item) = self.next(&source)? else {
            return Ok(false);
        };
        let key = if func.is_none() {
            item.clone()
        } else {
            self.call1(&func, &item)?
        };
        change(parent, |t| {
            let By { look, .. } = t else { unreachable!() };
            *look = Some((key, item))
        });
        Ok(true)
    }
    fn group_outer(&mut self, parent: &V) -> Py<Option<V>> {
        change(parent, |t| {
            let By { generation, .. } = t else {
                unreachable!()
            };
            *generation = generation.wrapping_add(1)
        });
        loop {
            let (target, actual) = change(parent, |t| {
                let By { look, target, .. } = t else {
                    unreachable!()
                };
                (target.clone(), look.as_ref().map(|pair| pair.0.clone()))
            });
            if let Some(key) = actual
                && (target.is_none() || !self.same_or_equal(target.as_ref().unwrap(), &key)?)
            {
                let result = change(parent, |t| {
                    let By {
                        look,
                        target,
                        generation,
                        ..
                    } = t
                    else {
                        unreachable!()
                    };
                    let (key, _) = look.as_ref()?;
                    *target = Some(key.clone());
                    *generation = generation.wrapping_add(1);
                    Some((key.clone(), *generation))
                });
                if let Some((key, generation)) = result {
                    let g = Group {
                        parent: parent.clone(),
                        generation,
                    }
                    .cursor();
                    return Ok(Some(V::tuple(vec![key, g])));
                }
            }
            if !self.group_read(parent)? {
                return Ok(None);
            }
        }
    }
    fn group_inner(&mut self, parent: &V, token: u64) -> Py<Option<V>> {
        let (valid, empty) = change(parent, |t| {
            let By {
                look, generation, ..
            } = t
            else {
                unreachable!()
            };
            (*generation == token, look.is_none())
        });
        if !valid || empty && !self.group_read(parent)? {
            return Ok(None);
        }
        let keys = change(parent, |t| {
            let By {
                look,
                target,
                generation,
                ..
            } = t
            else {
                unreachable!()
            };
            if *generation != token {
                return None;
            }
            Some((target.clone()?, look.as_ref()?.0.clone()))
        });
        let Some((target, key)) = keys else {
            return Ok(None);
        };
        if !self.same_or_equal(&target, &key)? {
            return Ok(None);
        }
        Ok(change(parent, |t| {
            let By {
                look, generation, ..
            } = t
            else {
                unreachable!()
            };
            if *generation == token {
                look.take().map(|(_, v)| v)
            } else {
                None
            }
        }))
    }
}
