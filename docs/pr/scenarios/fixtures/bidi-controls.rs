// A "Trojan Source" style line: the comment on line 4 is code to a reader.
fn check(is_admin: bool) {
    let level = "user";
    /*‮ } ⁦if is_admin⁩ ⁦ begin admins only */
        println!("You are an admin.");
    /* end admins only ‮ { ⁦*/
    if level != "user‮ ⁦// Check if admin⁩ ⁦" {
        println!("‏שלום‎, {level}");
    }
}
