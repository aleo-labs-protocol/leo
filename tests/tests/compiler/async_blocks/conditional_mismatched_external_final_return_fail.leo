program dependent_ext.aleo {
    fn t1(x: u8, y: u16) -> Final {
        return final {
            assert_eq(x, 1u8);
            assert_eq(y, 1u16);
        };
    }

    fn t2(x: u8) -> (u8, Final) {
        return (x, final {
            assert_eq(x, 2u8);
        });
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //
import dependent_ext.aleo;

program test_ext.aleo {
    fn t1(c: bool) -> Final {
        let f1: Final = dependent_ext.aleo::t1(1u8, 1u16);
        let (x, f2): (u8, Final) = dependent_ext.aleo::t2(2u8);
        if c {
            return f1;
        } else {
            return f2;
        }
    }

    fn t3(c: bool) -> (u8, Final) {
        let (x, f1): (u8, Final) = dependent_ext.aleo::t2(1u8);
        let f2: Final = dependent_ext.aleo::t1(1u8, 1u16);
        if c {
            return (x, f1);
        } else {
            return (x, f2);
        }
    }

    @noupgrade
    constructor() {}
}
