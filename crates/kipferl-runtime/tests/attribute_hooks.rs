//! Attribute hooks and descriptors that remove themselves, or free memory, while they run.

use std::process::Command;

#[expect(
    clippy::expect_used,
    reason = "The regression harness must fail if the child runtime cannot be launched."
)]
fn assert_prints(source: &str, expected: &str) {
    let output = Command::new(env!("CARGO_BIN_EXE_pocketpy-kipferl"))
        .args(["-c", source])
        .output()
        .expect("run the runtime");
    assert!(output.status.success(), "{source}\n{output:?}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        expected,
        "{source}"
    );
}

#[test]
fn a_descriptor_can_remove_itself_while_it_runs() {
    assert_prints(
        r"
import gc

class Field:
    def __init__(self):
        self.names = ['a' * 9, 'b' * 9]
    def __get__(self, thing, owner):
        del owner.field
        gc.collect()
        junk = [[i] for i in range(2000)]
        return self.names
    def __set__(self, thing, value):
        del type(thing).field
        gc.collect()
        self.names.append(value)
        print(self.names)

class Thing: pass

for use in (lambda: Thing().field, lambda: Thing.field):
    Thing.field = Field()
    print(use())
    print(hasattr(Thing, 'field'))
Thing.field = Field()
Thing().field = 'c' * 9
",
        "['aaaaaaaaa', 'bbbbbbbbb']\nFalse\n['aaaaaaaaa', 'bbbbbbbbb']\nFalse\n\
         ['aaaaaaaaa', 'bbbbbbbbb', 'ccccccccc']\n",
    );
}

#[test]
fn a_hook_can_remove_itself_while_it_runs() {
    assert_prints(
        r"
import gc

class Thing: pass

def store(self, name, value):
    del Thing.__setattr__
    gc.collect()
    object.__setattr__(self, name, [value])

def load(self, name):
    del Thing.__getattribute__
    gc.collect()
    return [name]

def remove(self, name):
    del Thing.__delattr__
    gc.collect()
    print('removes', name)

thing = Thing()
for i in range(3):
    Thing.__setattr__ = store
    thing.first = i
    thing.second = i
    print(thing.first, thing.second)
    Thing.__getattribute__ = load
    print(thing.first, thing.second)
    Thing.__delattr__ = remove
    del thing.first
    del thing.first
    print(vars(thing))
",
        "[0] 0\n['first'] 0\nremoves first\n{'second': 0}\n\
         [1] 1\n['first'] 1\nremoves first\n{'second': 1}\n\
         [2] 2\n['first'] 2\nremoves first\n{'second': 2}\n",
    );
}

#[test]
fn hooks_that_call_themselves_end_with_an_error() {
    assert_prints(
        r"
class Store:
    def __setattr__(self, name, value): self.name = value
class Load:
    def __getattribute__(self, name): return self.name
class Remove:
    def __delattr__(self, name): del self.name
class Field:
    def __get__(self, thing, owner): return thing.field
class Thing:
    field = Field()

def store(): Store().name = 1
def remove(): del Remove().name
for use in (store, lambda: Load().name, remove, lambda: Thing().field):
    try:
        use()
    except RecursionError:
        print('stopped')
",
        "stopped\nstopped\nstopped\nstopped\n",
    );
}
