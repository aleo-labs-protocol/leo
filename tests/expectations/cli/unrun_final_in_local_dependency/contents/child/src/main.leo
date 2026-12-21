program child.aleo {
    mapping m: u8 => u8;

    fn put(k: u8) -> Final {
        return final { m.set(k, k); };
    }

    @noupgrade
    constructor() {}
}
