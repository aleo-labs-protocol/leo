/*
seed = 1

[case]
program = "empty_finalize.aleo"
function = "e1"
input = ["true"]
*/
program empty_finalize.aleo {
    fn e1(b: bool) -> Final {
        return final {
            let x: u8 = ((b ? 255u8 : 3u8) as u8);
        };
    }
    @noupgrade
    constructor() {}
}
