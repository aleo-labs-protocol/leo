/*
seed = 1

[case]
program = "dyn_record_const_cast.aleo"
function = "constant_fields"
input = []

[case]
program = "dyn_record_const_cast.aleo"
function = "mixed_fields"
input = ["3u8"]
*/

// A record literal whose fields are all constants can be cast to `dyn record`,
// just like one with a run-time field.
program dyn_record_const_cast.aleo {
    record R {
        owner: address,
        k: u8,
    }

    fn constant_fields() -> u8 {
        let d: dyn record = (R { owner: aleo1rhgdu77hgyqd3xjj8ucu3jj9r2krwz6mnzyd80gncr5fxcwlh5rsvzp9px, k: 1u8 } as dyn record);
        let v: u8 = d.k;
        return v;
    }

    fn mixed_fields(k: u8) -> u8 {
        let d: dyn record = (R { owner: aleo1rhgdu77hgyqd3xjj8ucu3jj9r2krwz6mnzyd80gncr5fxcwlh5rsvzp9px, k } as dyn record);
        let v: u8 = d.k;
        return v;
    }

    @noupgrade
    constructor() {}
}
