import parent.aleo;

program grandparent.aleo {
    fn main(k: u8) -> u8 {
        return parent.aleo::main(k);
    }

    @noupgrade
    constructor() {}
}
