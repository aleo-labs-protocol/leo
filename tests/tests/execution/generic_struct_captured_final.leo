/*
seed = 1

[case]
program = "gcf_top.aleo"
function = "main"
input = ["7u8"]
*/
struct GcfBox::[N: u32] {
    xs: [u8; N],
    tag: u8,
}

program gcf_base.aleo {
    mapping out: u8 => u8;

    // Case 1: local variable bound from a generic struct's array field without an explicit type
    // annotation and captured by `final { }`.
    fn store_field(k: u8) -> Final {
        let b: GcfBox::[3] = GcfBox::[3] { xs: [k, k + 1u8, k + 2u8], tag: k };
        let xs = b.xs;
        return final {
            out.set(0u8, xs[2u32]);
        };
    }

    // Case 2: generic struct instance captured directly by `final { }`, wrapped transitively.
    fn store_box(k: u8) -> Final {
        let b: GcfBox::[1] = GcfBox::[1] { xs: [k], tag: k + 5u8 };
        return final {
            out.set(1u8, b.tag);
        };
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //
import gcf_base.aleo;
program gcf_mid.aleo {
    fn relay_box(k: u8) -> Final {
        let f: Final = gcf_base.aleo::store_box(k);
        return final {
            f.run();
        };
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //
import gcf_base.aleo;
import gcf_mid.aleo;
program gcf_top.aleo {
    fn main(k: u8) -> Final {
        let f1: Final = gcf_base.aleo::store_field(k);
        let f2: Final = gcf_mid.aleo::relay_box(k);
        return final {
            f1.run();
            f2.run();
            assert_eq(gcf_base.aleo::out.get(0u8), k + 2u8);
            assert_eq(gcf_base.aleo::out.get(1u8), k + 5u8);
        };
    }

    @noupgrade
    constructor() {}
}
