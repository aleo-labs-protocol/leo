/*
seed = 1

[case]
program = "test_cal_main.aleo"
function = "main"
input = ["5u8"]
*/
const N: u32 = 2u32;
const BASE: u32 = 1u32;
const N2: u32 = BASE + 1u32;
export const M: u32 = 2u32;

program cal_dep.aleo {
    mapping out: u8 => u8;

    fn store_local(x: u8) -> Final {
        let a: [u8; N] = [x, x + 1u8];
        return final {
            out.set(0u8, a[0u32] + a[1u32]);
        };
    }

    fn store_param(a: [u8; M]) -> Final {
        return final {
            out.set(1u8, a[0u32] + a[1u32]);
        };
    }

    fn store_nested(x: u8) -> Final {
        let m: [[u8; BASE]; N2] = [[x], [x + 3u8]];
        return final {
            out.set(2u8, m[0u32][0u32] + m[1u32][0u32]);
        };
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //
import cal_dep.aleo;
program cal_mid.aleo {
    fn relay_local(x: u8) -> Final {
        let f: Final = cal_dep.aleo::store_local(x);
        return final {
            f.run();
        };
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //
import cal_dep.aleo;
import cal_mid.aleo;
program test_cal_main.aleo {
    fn main(x: u8) -> Final {
        let f1: Final = cal_dep.aleo::store_local(x);
        let f2: Final = cal_dep.aleo::store_param([x, x + 2u8]);
        let f3: Final = cal_dep.aleo::store_nested(x);
        let f4: Final = cal_mid.aleo::relay_local(x);
        return final {
            f1.run();
            f2.run();
            f3.run();
            f4.run();
            assert_eq(cal_dep.aleo::out.get(0u8), 2u8 * x + 1u8);
            assert_eq(cal_dep.aleo::out.get(1u8), 2u8 * x + 2u8);
            assert_eq(cal_dep.aleo::out.get(2u8), 2u8 * x + 3u8);
        };
    }

    @noupgrade
    constructor() {}
}
