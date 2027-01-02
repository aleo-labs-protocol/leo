// Guarded mapping reads in a `view fn` lower to `get.or_use` so flattening does not
// execute `get` unconditionally on a missing key. When the active path guard does not
// already imply presence, an active-path `contains` assertion preserves missing-key
// failure semantics; unconditional reads remain `get`.

struct Entry {
    a: u8,
    b: u32,
}

program test.aleo {
    mapping m: u8 => u8;
    mapping entries: u8 => Entry;
    mapping arrs: u8 => [u8; 3];

    fn dummy(x: u32) -> u32 {
        return x;
    }

    view fn get_or_default(k: u8) -> u8 {
        if m.contains(k) {
            return m.get(k);
        }
        return 77u8;
    }

    view fn inverted_guard(k: u8) -> u8 {
        if !m.contains(k) {
            return 77u8;
        }
        return m.get(k);
    }

    view fn computed_branch(k: u8) -> u8 {
        if m.contains(k) {
            let v: u8 = m.get(k);
            return v + 1u8;
        }
        return 77u8;
    }

    view fn assert_if_present(k: u8) -> u8 {
        if m.contains(k) {
            assert_eq(m.get(k), 5u8);
        }
        return 77u8;
    }

    view fn guarded_by_flag(k: u8, flag: bool) -> u8 {
        if flag {
            return m.get(k);
        }
        return 77u8;
    }

    view fn ternary_get(k: u8) -> u8 {
        return m.contains(k) ? m.get(k) : 77u8;
    }

    view fn nested_early_return(k: u8, flag: bool) -> u8 {
        if flag {
            if !m.contains(k) {
                return 77u8;
            }
            return m.get(k);
        }
        return 88u8;
    }

    view fn struct_value(k: u8) -> Entry {
        if entries.contains(k) {
            return entries.get(k);
        }
        return Entry { a: 1u8, b: 2u32 };
    }

    view fn array_value(k: u8) -> [u8; 3] {
        if arrs.contains(k) {
            return arrs.get(k);
        }
        return [1u8, 2u8, 3u8];
    }

    view fn unconditional_get(k: u8) -> u8 {
        return m.get(k);
    }

    @noupgrade
    constructor() {}
}
