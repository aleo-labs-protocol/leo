// Depends on `outer_lib` only, not on `dep_lib`.
program app.aleo {
    fn call_direct(x: u32) -> u32 {
        return outer_lib::direct::[2u32](x);
    }

    fn call_nested(x: u32) -> u32 {
        return outer_lib::nested::[3u32](x);
    }

    @noupgrade
    constructor() {}
}
