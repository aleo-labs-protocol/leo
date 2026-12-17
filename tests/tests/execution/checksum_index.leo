/*
seed = 1

[case]
program = "checksums.aleo"
function = "main"
input = ["3u8"]
*/
program child.aleo {
    fn dummy() {}

    @noupgrade
    constructor() {}
}

// --- Next Program --- //
import child.aleo;

program checksums.aleo {
    mapping m: u8 => u8;

    fn main(a: u8) -> Final {
        return final {
            let c: [u8; 32] = std::ctx::checksum();
            m.set(a, c[0u32]);
            let f: [u8; 32] = std::prog::function_checksum::[checksums.aleo, 'main']();
            let d: [u8; 32] = std::prog::checksum::[child.aleo]();
            m.set(f[1u32], d[31u32]);
        };
    }

    @noupgrade
    constructor() {}
}
