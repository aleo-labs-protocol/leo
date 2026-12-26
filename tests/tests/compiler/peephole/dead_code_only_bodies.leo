// snarkVM needs an instruction in closures and constructors, but not in functions and views.
program test.aleo {
    fn main(b: bool) -> bool {
        let x: u8 = ((b ? 255u8 : 3u8) as u8);
        return keep(b);
    }

    fn entry(b: bool) -> bool {
        let x: u8 = ((b ? 255u8 : 3u8) as u8);
        return b;
    }

    view fn look(b: bool) -> bool {
        let x: u8 = ((b ? 255u8 : 3u8) as u8);
        return b;
    }

    @custom
    constructor() {
        let x: u16 = (std::ctx::edition().add_wrapped(1u16) as u16);
    }
}

@no_inline
fn keep(b: bool) -> bool {
    let x: u8 = ((b ? 255u8 : 3u8) as u8);
    return b;
}
