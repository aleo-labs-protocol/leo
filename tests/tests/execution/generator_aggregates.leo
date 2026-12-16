/*
[case]
program = "generators.aleo"
function = "main"
input = ["3u8"]
*/
struct S {
    a: u8,
    g: group,
}

program generators.aleo {
    record R {
        owner: address,
        g: group,
    }

    fn main(x: u8) -> (S, R, [group; 3], [group; 2]) {
        let g: group = std::grp::aleo_generator();
        let s: S = S { a: x, g };
        let r: R = R { owner: std::ctx::signer(), g: std::grp::aleo_generator() };
        let powers: [group; 251] = std::grp::aleo_generator_powers();
        return (s, r, [g, powers[3u32], g + 0group], [g; 2]);
    }

    @noupgrade
    constructor() {}
}
