program dependent.aleo {
    fn check(x: u8, y: u16) -> Final {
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
    fn early_return(c: bool) -> Final {
        let external: Final = dependent.aleo::check(1u8, 1u16);
        if c {
            return external;
        }
        return final { external.run(); };
    }

    fn tuple_return(c: bool) -> (u8, Final) {
        let external: Final = dependent.aleo::check(1u8, 1u16);
        let output: (u8, Final) = (1u8, external);
        let local: Final = final { external.run(); };
        if c {
            return (0u8, local);
        }
        return output;
    }

    @noupgrade
    constructor() {}
}
