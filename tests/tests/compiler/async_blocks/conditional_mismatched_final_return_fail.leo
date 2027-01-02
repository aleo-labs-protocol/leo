program dependent.aleo {
    fn t1(x: u8, y: u16) -> Final {
        return final {
            assert_eq(x, 1u8);
            assert_eq(y, 1u16);
        };
    }

    @noupgrade
    constructor() {}
}

// --- Next Program --- //
import dependent.aleo;

program test.aleo {
    mapping m: u8 => u8;

    fn t1(c: bool) -> Final {
        let f: Final = dependent.aleo::t1(1u8, 1u16);
        if c {
            return f;
        }
        return final { m.set(0u8, 1u8); f.run(); };
    }

    @noupgrade
    constructor() {}
}
