//! What the check refuses by name: names the project never writes, and endings of files it never
//! holds. No name stands here in clear: each is the SHA-256 fingerprint of its text in small
//! letters, its words joined as `crate::words` joins them. The check gives the fingerprint of what it reads and compares, so
//! that a refusal says where a name is without writing it.
//!
//! The list in clear is kept by the maintainer, out of the repository, with the script that
//! writes the lists below.

use sha2::{Digest, Sha256};

/// Fixed (format): the bytes of a fingerprint of SHA-256.
const FINGERPRINT_BYTES: usize = 32;

/// Fixed (format): the base the fingerprints are written in.
const HEXADECIMAL: u8 = 16;

/// Fixed (format): the digits a byte takes in that base.
const DIGITS_OF_A_BYTE: usize = 2;

/// The SHA-256 fingerprint of a name in small letters, its words joined.
pub type Fingerprint = [u8; FINGERPRINT_BYTES];

/// Fixed (structure): the most words of a line joined into one name.
pub const LONGEST_JOIN: usize = 3;

/// Fixed (structure): the bytes of the shortest and of the longest name of the lists: a text
/// shorter or longer is none, and its fingerprint is not taken.
const NAME_BYTES: (usize, usize) = (3, 26);

/// The names refused in every text file and in every path, sorted.
pub const REFUSED_NAMES: &[Fingerprint] = &fingerprints([
    "00479cd598180fcdb67c97d4f8faf11d8205cb461d7335d16683f1c48697e50e",
    "0173ce20fcf0e326bf400aec2df2fec26381b4645178495d9c442735ffb5ceaf",
    "01a7d567e7395ea3eed749f038e4333139515d59d9e9d8d7d5c4cc1738f67979",
    "01becd57d84a1b9b50cfcb9e888ec23cdf08fba3ae6f3dcbe60520d6e49b50d3",
    "0247ea5c4be35125957b7bd711a7c2149361fb25e6b3f5d399c5b81b83edd88d",
    "060fe270ca8bb3f68c75481a755499e6ebb29f6673580a9a202fe4da69cd5cea",
    "075f29c8601a7f424440066c7e5cd43f30275e199e0093051ad0e59c966886f2",
    "0885cac1d1aefea6d3fa413242470963593cda693457a7a196d76706350047c8",
    "094e42bc1e5f2ca73b06ba972284f451fc7644aecb9086e7df5fac116c63ae18",
    "09ce073b0f4339b7f1a657ceb054166e2eb42b2cd37867c98d558e0f52517993",
    "0f093e2b7f608f045b263e482462f50bc22bb9caacff18aa7279dac527d9aea3",
    "10a74cf5b6f16e8ae6f3f0394e03608170738b702ce4fa331fe906a969f2cfed",
    "12a213798da32b07e955c08d4a63357c57889635c42976021d81839f76297299",
    "12d75247372202113f16983c214e71bf52777241b4083d63721f9b8476e48f21",
    "15c5e1679f6a2c48b4cf5c42962bf259d7ea4ed82cc3214430bce4e419fce09a",
    "1677c82942f3a60f5dba4d6d5b36773d944dfa0c45311d002643ad719f2ffded",
    "18cfb9e727d24098b304f3f57c6a8221209e6d2458dd61ac73b1da152bb2334f",
    "1ddb9d47febe71a9addf98ba893defe24f5dbf28b1631d504795bb746af5d100",
    "22b803dac4c31363f4bb87713211ec29fd197c09e012aba91ff2273a83737435",
    "22fe1b669285c9ae71edb6567904bd236f79b9fd7fc8a7c7249713638f16f6ab",
    "28ab7f1620ee84f641bfe56fa08b5b474e4c7b84546e53a33d3030aeb663db1f",
    "28c9483d0805aa42d0bfe2feab26d4fb95dd995b6412faecb40267182415d271",
    "2c201fc5a7bf751155012e45a0b99fffe1b32a852107f64d2c6c1dbd7a0fb5c6",
    "32ffffacc6921f14ee167ded9b521ded964e70198255dd8e4b1adf3ea52aba37",
    "3311a9e22b456dd1b95313fba47b13c9939319a76afd8df5467b21457d0d5787",
    "37377e5d5e8da8a9dcd550db17bb7eea49af87b782a872c87c2f9368f8c0566f",
    "38850c57f7e84ee1f833d5d51106a789949cc2247b4cbfa9b7782c839e8c0cbc",
    "39b3e32ea402430dbca1b9e16ccc036f97ea7113eb5a120ead026c7e69034a93",
    "3bc607f4d10256ec93f5e9271adc7fdacaf176bf58bcaed5637fd9c3885bb414",
    "3dcd7ba44d7a6d55a9d9cad97cf29900b726154cbc0a2a627b4ad744f52d49c2",
    "3edec2353f5f1af480be3f5d3f66fe1035c422a32a9cbbfd74db8f9b99d93c88",
    "422d8996122939bea3de452ba456f6949f8e9d7d7576e67cd2c90e6c91fbe081",
    "435f6066dd810c2f937af011756b083a3d3f85e6d44e0c5b21ab6e6104a14477",
    "4363a710ad648199335207b76edb0b06c3382145b598ffc269be256c30193317",
    "43dc59a880cb3f1dd686a6fa16aef336e4a197d82b62af9168865b310d397812",
    "46aa21167a70a78aff97f1650075ea29b8776218faf6a13955a05fdd17d0c279",
    "4738eefb46577cbdaee082bf7f97c35a91459c572c1bdacb2174399f39d7a652",
    "495575dd09095e51ae2da24969a424d41aa82bf470fbec2560f8e08a138b3c5a",
    "496d912f5523480fec9bc05a8310bc4ae18574f5837f2ac003c65d1a9e405842",
    "49fb4900e59f74d7e4687826e1a22041fd2dc7e8b056f93acb1892ac8850f27d",
    "4bc7f6fc0a8c073fd2fc62d0bb2dff3b617c08803bafb0dc71eed32948259a4d",
    "4bfc61989b80e30a64783607f5081f52a3a1cbbc8990599581143bee6bf6c50a",
    "4ea41f0a99e244a78e4bd3b5a0a971660967d0e725426cc43fe76e896047d23d",
    "4fc5203b082267aa6aef4633c309caeb546616a050c1c85974a33bb6adaffabd",
    "53c6dad5e8174f11354cb1f84d6c4f2010a2668069af844d4349d5fcd3df8dc8",
    "55e6567308a2ed4c5df2e681f832a599c0f667309b3b638fb3224d3928fced1f",
    "5a80e4ba8e6d04259aafa4166f6bc6b1875ffd8396a632997a03e6dabfae12ad",
    "5c004523cc98d6140c479f6b387a9d3fd91a7e02351b87924c0c4b0858ac780e",
    "62339083cc8cc19287a7207ec82f1766154c0512997082fdb4550e45abc11635",
    "638f68b8b40e7a47b0bda60c968bf40755767aa51d9d73ff118af278107ce48f",
    "64f023adc5b260009ff042244b01cf54b78484e6c32cbdff2bfdf853851f8e80",
    "6737da25fcaf92b8707cfbc702f217c5d4c0034eb75a68f16716439d50840a79",
    "68af98f6b3bb98b60da492737a86f952a868f9f27e0fb2d6ec547f96084c7508",
    "6c2949a5b9698d223e285bc41038564e8626724885349976073ced55302fa3df",
    "6d2a1ac430abedf22ce693ace36907c91a007cb813a16a3c90f681e95af3eaed",
    "6e20bfe024a5986238f0a54468c2a619ed2b658b347d1cffc6b2a0827b5942f0",
    "6eefd50eaf314e4c463565983149b1decc4603af316636e67b2269bcaba024f1",
    "6f744188ef937ce4aebc87127b9e5a0c9d17fefb66f6ad6fe684eab568c083d6",
    "780a42eeaad72a9620a761cff6e58c967e7d348fc2a4472530a3012c8b75204a",
    "7e1e08b0780d90d3f7b015cce5f3e85228ae1488b9bcc60658f3011369d7b980",
    "7f97a19ddd69401e8824a448cf56a536fd7a2396061c8625fe3b9470e83ce728",
    "82029414a18f2056ef15519bd001c40dbbd2d7fc42b8db8bc6955ec4b9ce1522",
    "86f2bd447130a52cfc146dfa5ab3f95b6a6a9ad21103fdf81500ce58ac2eb0a0",
    "87989a983afc8dc6a56ec015700fd0d524a6480d62d4331652502230215b58e9",
    "87d43e69a1b156c1038769e6817b7a89450b809ea656d95110cb7044a98526c8",
    "88670bf6f7563a74404a67a9f22b0c09d6fe5e458e0a7568aa6efa73baf8825e",
    "8a0fca169e3eccb5e0f68d007b579d14c29c8aa6c3c6463df4d76a04bf28314e",
    "8dc3462ec6f58c631e2770474e509b69f7d8d68b739f4c36a023dddd7f0ce633",
    "8f0370730ef6018f40638ac0b4402e8fd81a35f41511571bbd6708f2b544b9c1",
    "9133cef75d0f779f2625ecb2d0a9b385e3ff78def57018f05e22b9b4e37eb0e4",
    "920bce366226dadd166cbf4054af5a6fbecbe871897bc4df6f0eb98f3b4a5e39",
    "9439e523f5a930f99f13ac02bd9454ce6f5fb055fdd37da27ba5f5c5cba8a3ef",
    "945b8b547db583736a569f3ce115642f07a497e5b7c7b687843f14bdaed805e6",
    "992f4eb241ee6eefe4928025a2747db08b919834c93c5f5741725fa26b633841",
    "9b04252083dfa6572d32488106034e4c013d75166ef50373521280c23792a679",
    "9dead6b3336845b8a2d88d6b234e1f8df698ad063df1133e3113d2b992d26f57",
    "9fe3b18c44622d610936f3e5c4c8736496cdc77af649c769fe626f4a107461cb",
    "a125185e88dce0ed8cea9eaf905148b09d8b1d6ebb628e1ed0ebd0777fe187be",
    "a2f7439195daa51a38df8659c96bc33fdf8774078abe2948d45d9eecf80a71c3",
    "a551bead2df88d021a1a03cb5b0f8863d50c901b919018987864594b41d8bbd8",
    "a5790b06f63b7c1646f0de34b44fc108377a02fb07aa60b83aaff44deed06398",
    "a61fdecb3dd9259eff092dfa7e98293e72d5d5c58cb7884155167c73d3df2a00",
    "a95db5b0ac159e4384ff55ef91c94a98dc563d66a88e7b027fcd5190c0f5bed5",
    "aa9bfc6a1553651ad449c2ac5f561ba72a8d3194017248f64783fef90b1d7fbc",
    "acb7d01721086dd4a76f61bae525a565cbb2d62ea7480dd59da101c7fc6d3025",
    "acf0b86d869db24435aa01546d71371829a7712d3ef5dd6f90040a2d5f03384a",
    "b1ece0f3fb4f7be072543180ff03e21b7b094b69fb6a7f4d48cb170282cd967a",
    "b5f4aded7e9bfd0a19bb00fb75a6fe203e97360f17a4d747b752cdc15b58b3b2",
    "b64ff07bdba7dbab7beaca0385f4b82e35471bd2eed235eaa1eedd2d3e5b324f",
    "b7b7b3ff717b6932716d2be65950b76f9ef80db8f78c7d5c118583d2269cafa1",
    "ba85051d97d6042db2bddf85a3a97e520406753942a0d87ba59c529202482fbc",
    "bc986c04d2c1bfc5a6cedeb96e9795b4a6450b20d1170695ec941a8bedd97625",
    "bf2daaac2ad8e05e8606e1baaee21c68a3f14b79124cb728ad9c696a8066208c",
    "c58c0abea1e77f7ac38805e93291137aee7effa12c8751db68613fdeba01ad8c",
    "c5a65c31a54222b7507ebf9d08294f98a46ed4c0e325dfb34449569365660c83",
    "c629695bba3cbb3a0fb0eab3a7746c72836fecb938073f483627bb144ebbfeb6",
    "c95215f8924218226ef8453464d98e4f6a0f10bd03848daf1d80384d78042e88",
    "cddac413ce4ba9d4cda76fe0c1b9b76a565a918eb71202f024234fd3b72b6afe",
    "ceb061d59fad7a29c5c83cb6052c6e76da69835c3469f3190e2b3e44418f7438",
    "d36e5a1a7a3c45ce282d8aaaf7dd105ca8ef48e0bf10c8f855fdcca4c5029871",
    "d39455d707d7fb58c43ed34f596eef9f034b59ab6c3df1b15df994af9baeba79",
    "d671d9665855a8aebc1e569c88e8a104593b17554a61d2f8c33c71d73e3ec7fb",
    "d897d9f816b02ee66b9d3e0be5b232bf93739abe0e82312dc4949e3c8d8e6c89",
    "e4026d6eee3e5d8b77c3d3a09da96981cfe4bcf98e1a6579d66c4c52c8b00a6a",
    "e6294b3dfbbd9d75f24b40da077bc2879bafad6e2354e0622c2c3ea081042d11",
    "e745d36c29e6e1843427e3ea90b6844d81807f2f2e403099881e08351d08dd7e",
    "e87b1c6a38810cad3306013ddb0abe2b9d5f0815913cd348e9b5ff7b093fb47e",
    "e9bdc03db3c2694748428e64457e6dff5da86ebc73f3b31354ddc85a479a68de",
    "e9db251f8724021cd8e8731c42b4ec2bbad7689f976e59e92d2fb3edea714de4",
    "ebc98ce04a8d2b1dbcb15cec859ea97743f6a8b600b79374dd780159baf00caf",
    "ec2df8b0c57f10737da172992e3991293b07509b9a19674cbfbdaa478c8c82d9",
    "ed2824e8980b91e5bfa24f24a45a5c78affec435a8e1e0efdc123fb5324e0395",
    "f1c122dbb915680e7565ad483941b3cd1b5e9021ef5fc987faeaf23ccb0fe4a9",
    "f1fa3d620a6278465cc907aa6e93381e52f1165e5b225423a06a2d791b09a216",
    "f74d960b83ec72686e1165c55ac93e4864c8a3e67bf8253128362acc67f5dda6",
    "f8280e384f03f0718fa7a31a42e1131b8f6822bf4362414fb88fd3062c911c58",
    "f8aaf83ec3b5ea0a9427aa217f34df44525d5db05c801c8608e88307df74b9b1",
    "f91ed297f61bb95f5fd1540569826a5593aba39604b34f50cc5a7fa1f43189eb",
    "ffeed04fa022d9df83b451376d1dc2a1dc3185ad41237441957083ac040e8644",
]);

/// The names refused in the code and in the user documentation only, sorted: elsewhere, they are
/// general words of the trade.
pub const REFUSED_NAMES_IN_CODE: &[Fingerprint] = &fingerprints([
    "110121d23171d61d9860fbf19cca4b582c2a8fd3bafb2624c41c51073ef7f648",
    "34576a893feea4df7e9bcae74854269bb9345f98a191c973b874ff268c71ea71",
    "3db52ade1175fb6f15eeca29abe7dbd44931a18eabb665396c9b584bf46de8ce",
    "7609820e9dd2fe130dc0591de162884db215ee1f6d3a3533ed583929357b28a2",
    "c2753846ba45c2a2ddfc8eae362fb89071ed5e4253e7a73b9e27696bd01beecd",
]);

/// The names refused as the name of a thing (a file, a folder, a package, a crate) only, sorted: in
/// a text, each is a common word, such as a unit.
pub const REFUSED_NAMES_OF_THINGS: &[Fingerprint] = &fingerprints([
    "456f45fddc2e725c2948d03317e2262c2ec8e86745af28dc7b2221987b858b50",
    "6f7225700e13b04300356be72ada18729a013075300e05f28d456e0a130ec844",
]);

/// The endings of a file refused anywhere in the repository, sorted: what follows the last point
/// of its name, or the last but one.
pub const REFUSED_FILE_ENDINGS: &[Fingerprint] = &fingerprints([
    "2db9973879a6455f0f1f28fe6bf0171127514f023b9d4def8ad6333dfcb7df9d",
    "50504f1525fb904fa85e04a883146e4af1710c26d04d6ad7dadff5c56534ffee",
    "6f035431066627998c5d270b189bcee827ec812eb060709e23aaca3edf3ce4ec",
    "86139b4c194af27ebd907cc641f1827649603b40b656499110d3d894f9468a8b",
    "93e4834e445ce064abc86892a076062ef2d79ab6392792b605973f153d87dd58",
    "ab2318392fee747b2269c5da107bf60ef839825184a3d7f5d9455b6d37f6bde2",
    "b924136b6fe761a2fdf0a713d10b45bc5c07aa8744949e688fcc0663e47237fd",
    "efcba552bd72ec1fee3ad23cd1a2d366ee30b4798e03b3a40f01ce68e1c892eb",
    "f75c72f619c834df67ead71ce04b2492c5b469f857a3c618e56363d34fd02075",
    "f91ed297f61bb95f5fd1540569826a5593aba39604b34f50cc5a7fa1f43189eb",
]);

/// What a refusal of a name says.
pub const REFUSED_NAME: &str = "a name the project never writes: the engine has names of its own";

/// What a refusal of a file by its ending says.
pub const REFUSED_FILE: &str = "a file of a kind the repository never holds";

/// Whether `text`, in small letters, is one of the texts of `lists`.
pub fn is_listed(text: &str, lists: &[&[Fingerprint]]) -> bool {
    let (shortest, longest) = NAME_BYTES;
    if !(shortest..=longest).contains(&text.len()) {
        return false;
    }
    let fingerprint: Fingerprint = Sha256::digest(text).into();
    lists
        .iter()
        .any(|list| list.binary_search(&fingerprint).is_ok())
}

/// The fingerprints `texts` write in hexadecimal, read at compile time: a text of another length
/// or with another character does not compile.
const fn fingerprints<const N: usize>(texts: [&str; N]) -> [Fingerprint; N] {
    let mut all = [[0; FINGERPRINT_BYTES]; N];
    let mut index = 0;
    while index < N {
        let digits = texts[index].as_bytes();
        assert!(
            digits.len() == DIGITS_OF_A_BYTE * FINGERPRINT_BYTES,
            "a fingerprint has 64 digits"
        );
        let mut at = 0;
        while at < FINGERPRINT_BYTES {
            let first = DIGITS_OF_A_BYTE * at;
            all[index][at] = HEXADECIMAL * digit(digits[first]) + digit(digits[first + 1]);
            at += 1;
        }
        index += 1;
    }
    all
}

/// The value of a digit in hexadecimal.
const fn digit(character: u8) -> u8 {
    match (character as char).to_digit(HEXADECIMAL as u32) {
        Some(value) => value as u8,
        None => panic!("a fingerprint is written in hexadecimal"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lists are searched by halves: each is sorted, and holds no fingerprint twice.
    #[test]
    fn each_list_is_sorted() {
        for list in [
            REFUSED_NAMES,
            REFUSED_NAMES_IN_CODE,
            REFUSED_NAMES_OF_THINGS,
            REFUSED_FILE_ENDINGS,
        ] {
            assert!(!list.is_empty());
            assert!(list.windows(2).all(|pair| pair[0] < pair[1]));
        }
    }

    /// The word invented for the tests is in the list, and a text near it is not.
    #[test]
    fn the_invented_word_is_listed() {
        let name = concat!("vraxo", "lith");
        assert!(is_listed(name, &[REFUSED_NAMES]));
        assert!(!is_listed(name, &[REFUSED_NAMES_IN_CODE]));
        assert!(!is_listed(&name[1..], &[REFUSED_NAMES]));
        assert!(!is_listed("", &[REFUSED_NAMES]));
    }
}
