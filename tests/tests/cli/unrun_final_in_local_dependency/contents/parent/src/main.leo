import child.aleo;

program parent.aleo {
    // The `Final` from `child.aleo::put` is never run: there is no final block.
    fn main(k: u8) -> u8 {
        child.aleo::put(k);
        return k;
    }

    @noupgrade
    constructor() {}
}
