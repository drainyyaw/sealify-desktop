import type { CloudTrack } from './SoundCloud';

export type Mix = {
  title: string;
  genre: string;
  cover: string;
  lineup?: string[];
  tracks: CloudTrack[];
};

function track(artist: string, title: string, path: string, widgetId: string, durationMs: number, artwork: string): CloudTrack {
  return {
    artist, title, url: `https://soundcloud.com/${path}`, widgetId, access: 'widget',
    durationMs, artwork: `https://i1.sndcdn.com/${artwork}`,
  };
}

export const moods: Mix[] = [
  {
    title: 'perc40 & makkgin', genre: 'Dark plugg', cover: 'Current',
    tracks: [
      track('perc40', 'we so proud of him (OsamaSon)', 'perc40/osamason-we-so-proud-of-him-prod-perc40', '1790986426', 115278, 'artworks-xzijSFWs9J7EP7c2-4bIUjQ-large.jpg'),
      track('makkgin', 'Hip Hip Hooray (Hollowtiphero)', 'makkgin/hollowtiphero-hip-hip-hooray', '2089088529', 151249, 'artworks-WYEayYL5Gm4CBo2I-mCXuMg-large.jpg'),
      track('bluehunnidkb', 'Left 4 Dead (prod. perc40 & makkgin)', 'bluehunnidkb/left-4-dead-prod-perc40', '2462427453', 98734, 'artworks-r8SEiA1s4bSX3AwD-dtV6ag-large.jpg'),
      track('perc40', 'life (1oneam)', 'perc40/1oneam-life-prod-perc40', '1387071529', 90880, 'artworks-JOg560DWkqJnOl14-RsGO0A-large.jpg'),
      track('viss', 'picture perfect (prod. makkgin)', 'vissfd/picture-perfect', '2105734272', 139024, 'artworks-tInGpCa03ni0Neg2-ZhyZyQ-large.jpg'),
      track('makkgin', 'Sik (Pintscored)', 'makkgin/pintscored-sik-prod-makkgin', '2089083717', 125597, 'artworks-WYEayYL5Gm4CBo2I-mCXuMg-large.jpg'),
      track('perc40', 'pouring up (ohsxnta & wildkarduno)', 'perc40/ohsxnta-wildkarduno-pouring-up-prod-perc40', '1601135448', 89731, 'artworks-eEHElzaUYXxBVWje-ieZ0Bw-large.jpg'),
      track('makkgin', 'Day Gotta End (Rx Papi)', 'makkgin/7-rx-papi-day-gotta-end-prod', '1819194849', 125649, 'artworks-YZci2dtb6MjIjjUt-aqs9Xw-large.jpg'),
    ],
  },
  {
    title: 'майнкрафт звучок', genre: 'интернет-рэп', cover: 'Pixel',
    tracks: [
      track('мистер модератор', 'занозы', 'mrmoderator/zanozy', '2256207458', 108460, 'artworks-3Htq9E2hlvyFY7Bj-dK4jGw-large.png'),
      track('лаф', 'временные петли', 'lafkrat/timeloop', '2252737997', 119223, 'artworks-OWtgHI1h7V5iGPVl-yaPKGQ-large.jpg'),
      track('лоло', 'Двор', 'mucteplolo/dvor', '2338355375', 114187, 'artworks-ScQ1pcoqAlm2n6oG-4TUTIw-large.png'),
      track('капустные эпизоды', 'в доми', 'k4pust4g4ng/v-domi-difchumi-oyukoooo-kviti', '1869176175', 134844, 'artworks-vgMJaLqdq2O59zu0-LkLffA-large.jpg'),
      track('капустные девочки', 'бесит (feat. мистер модератор)', 'kapustnye-devochki/besit-3', '2367798797', 111857, 'artworks-5Xs0oMFKlcWjDutv-gStfNw-large.jpg'),
      track('sqwore', 'холодное оружие (feat. rizza)', 'sqwhore/xolodnoe-oruzhie-w-rizza', '1677621993', 134165, 'artworks-bMmb2fNg759t9lgw-f24c3w-large.jpg'),
      track('мистер модератор', 'зомби (feat. лоло)', 'mrmoderator/zombi', '2126817237', 99004, 'artworks-velVzXxCAxIaB68i-POPhOg-large.png'),
      track('лаф', 'нарратор', 'lafkrat/narrator', '2168940447', 144039, 'artworks-LbMewjv5ttim5eyl-JVgHxA-large.jpg'),
      track('лоло', 'Становлюсь другим', 'mucteplolo/stanovlyus-drugim', '2176712001', 111334, 'artworks-K5f6z5voGKYUM6oB-vFooGQ-large.png'),
      track('капустные эпизоды', 'йогуртт', 'k4pust4g4ng/jogurt-angeshk-kuriniiiv', '2115343464', 104725, 'artworks-5cxuA5ZboXAyYjs5-H0HGZQ-large.jpg'),
      track('sqwore', 'аквариум', 'sqwhore/akvarium', '1677687432', 107154, 'artworks-mZ8Oy9T5UrQ47REV-zCGDLg-large.jpg'),
      track('мистер модератор', 'королевство (feat. лаф)', 'mrmoderator/korolevstvo', '2190114859', 75468, 'artworks-zNA2ST4ZAy3IkLJS-xkDx3A-large.png'),
      track('капустные девочки', 'моногатари (feat. sqwore)', 'kapustnye-devochki/monogatari-4', '2367798788', 131034, 'artworks-5Xs0oMFKlcWjDutv-gStfNw-large.jpg'),
      track('sqwore', 'звезда упала', 'sqwhore/zvezda-upala', '1677681528', 95608, 'artworks-mZ8Oy9T5UrQ47REV-zCGDLg-large.jpg'),
    ],
  },
  {
    title: 'когда много делея крч добавил и круто получилось', genre: 'jugg', cover: 'Bloom',
    tracks: [
      track('ocelot', 'everyday is the same', 'ocelotbruh/everyday-is-the-same-prod-me-n-kubelis', '2126545305', 99500, 'artworks-C8jcoXzxiQ9q3THK-8GmHKQ-large.png'),
      track('graphiklmao', 'feel (かんじる)', 'graphiklmao/feel', '2241223793', 146416, 'artworks-7znlE0tidMkw0x07-xlpcFA-large.png'),
      track('nuri july', 'we hurt them (feat. graphiklmao)', 'nurijuly/wehurtthem', '2305774280', 126902, 'artworks-Pqtt3iMKLmKfy3yd-76ZfDQ-large.png'),
      track('babyteen', 'thank you', 'teenbaby/thankyou', '2224591394', 88346, 'artworks-ahoSl2APRvTYb525-GIbKWw-large.jpg'),
      track('ocelot', 'loophole', 'ocelotbruh/loophole-prod-me', '2150833203', 86073, 'artworks-aGc8GTRcxv40r54H-ec2fjA-large.png'),
      track('graphiklmao', 'I find peace in bass', 'graphiklmao/imhappytobealive', '2279501642', 151536, 'artworks-kmAQcBbmpXfkbQnO-qAV9fA-large.png'),
      track('xannaholik', 'have u had enough', 'xannaholik/have-u-had-enough-of-me-already-prod-emmaa', '2126408157', 89966, 'artworks-YvogWJQ9KPl9JBWK-rk24pA-large.jpg'),
      track('nuri july', 'блум', 'nurijuly/blum', '2242253354', 66116, 'artworks-ht9uV815fpWbyWaI-8JCQyw-large.jpg'),
      track('graphiklmao', 'enough (feat. ocelot)', 'graphiklmao/enough-w-ocelot-prod-me', '2182508183', 124056, 'artworks-vG2zz9ACBrOnCy1w-gzQc7Q-large.png'),
      track('ocelot', 'cool jus do it (feat. babyteen)', 'ocelotbruh/cool-jus-do-it-w-babyteen-xannaholik', '2139962022', 112666, 'artworks-WpxLxcnti5e8juHI-mtiIDg-large.png'),
      track('nuri july', 'я странный / weird', 'nurijuly/weird', '2277877973', 76957, 'artworks-B1cdyUSgEZIlnrz2-jzaN6g-large.png'),
      track('heymylan', 'True', 'heymylan/true', '1295528407', 94276, 'artworks-ImiPZBVLGZkfwJPC-uSyReQ-large.jpg'),
      track('babyteen', 'schizo (feat. harle)', 'teenbaby/schizo', '1939680263', 64078, 'artworks-p7bPXHXyBaMYAd6a-WjkGDw-large.jpg'),
      track('graphiklmao', 'REP', 'graphiklmao/rep', '2463652179', 160075, 'artworks-9CMlKY4uPFF1AJ9b-xNP6OQ-large.jpg'),
    ],
  },
  {
    title: 'чисто пианинко соус', genre: 'Pluggnb', cover: 'Fern',
    tracks: [
      track('Summrs', 'Back 2 da Basics', 'summrs/back-2-basics', '1132258189', 138580, 'artworks-Z56S5YbQKzkRplSm-r5zM8Q-large.jpg'),
      track('Autumn!', "Can't Take It! (feat. Summrs)", 'twinuzis/cant-take-it-feat-summrs-prod', '500435886', 196615, 'artworks-000406037493-a2r7w3-large.jpg'),
      track('Lil Shine', 'Losing Myself', 'ilovelilshine/losing-myself-prod-xangang', '1373285977', 124918, 'artworks-Fi0qvnD6XnPuVjZL-GI1VYg-large.jpg'),
      track('Texako', 'CellPhone', 'texako/cellphone-prod-zjakkies', '749519299', 162168, 'artworks-000674340214-ymxlqw-large.jpg'),
      track('Izaya Tiji', 'Deeply', 'izaya1/deeply', '823335757', 194168, 'artworks-FzO6GhKU4srMQhEZ-yFzkMg-large.jpg'),
      track('Summrs', 'just cant', 'summrs/just-cant-prod-twinuzis', '1067452168', 142759, 'artworks-AEmQISUHcbt91YqN-mxS0ig-large.jpg'),
      track('Kankan', 'see u', 'fuckkkankan/see-u-prod-axjunior', '1293293326', 101642, 'artworks-f4q0hxUKnejXuTkz-BvbycA-large.jpg'),
      track('Lil Shine', 'KissMeThruDaPhone', 'ilovelilshine/kissmethrudaphone-prod-1kkyoto', '1998239095', 146547, 'artworks-rW2jzcOdybVceOco-2yViUA-large.jpg'),
    ],
  },
  {
    title: 'музыка для жырных', genre: 'burger music', cover: 'Burger',
    tracks: [
      track('khel', 'super duper', 'khelsending/superduper', '2222441003', 137648, 'artworks-VtyPUsgVRBQTu1hR-70J3Ew-large.jpg'),
      track('confetti', 'milkshake', 'charmconfetti/shake-it-up', '2266990262', 109636, 'artworks-kusDi18lzVL6KH6F-POoJDg-large.jpg'),
      track('slayr', 'Sloppy Joe', 'slayr/sloppy-joe', '2203704315', 146756, 'artworks-MUziqR8hSVI7jspv-Iw0gzg-large.png'),
      track('pop rocks', 'awesomeness', 'rocktillyoupop/awesomeness', '2284550543', 144039, 'artworks-iayRZy7gWO0KvFHH-vL8uqg-large.jpg'),
      track('confetti', 'upon a star', 'charmconfetti/upon-a-star', '2420135802', 151578, 'artworks-MHAlzgZcLPvxXdbQ-O14V0g-large.jpg'),
      track('khel', 'BREAK the SOUND', 'khelsending/break-the-sound', '2410447629', 165925, 'artworks-6mvr2XZEFQQVfahK-8Bi28Q-large.jpg'),
      track('knives', 'heartcrush', 'knaiyves/heartcrush', '2367002633', 207062, 'artworks-IDesDnsWpShRnqG5-MFfYVg-large.jpg'),
      track('slayr', 'Love Blur', 'slayr/love-blur', '2203702779', 166661, 'artworks-MUziqR8hSVI7jspv-Iw0gzg-large.png'),
      track('khel', 'steppin', 'khelsending/steppin', '2249324270', 122854, 'artworks-VtyPUsgVRBQTu1hR-70J3Ew-large.jpg'),
      track('confetti', 'spirit power', 'charmconfetti/spirit', '2240252690', 120033, 'artworks-Lftwy205olbhxwh2-7r18Rg-large.jpg'),
      track('slayr', 'Demigod', 'slayr/demigod', '2203703367', 167732, 'artworks-MUziqR8hSVI7jspv-Iw0gzg-large.png'),
      track('pop rocks', 'luck', 'rocktillyoupop/luck', '2386517139', 133333, 'artworks-gpWJBGBGDznSrE35-lsyQHg-large.jpg'),
      track('knives', 'lamb to the slaughter', 'knaiyves/lamb-to-the-slaughter', '2298597626', 154363, 'artworks-LygTz1ycC8Zn3ts4-dqNzbA-large.jpg'),
      track('confetti', 'army style', 'charmconfetti/army-style', '2288693615', 144500, 'artworks-ROiziLOD1pWwW7uX-P7UzEQ-large.jpg'),
    ],
  },
  {
    title: 'слюнявый саунд', genre: 'Rage', cover: 'Golden',
    tracks: [
      track('che', 'Tuesday', 'che/tuesday-2', '2342295026', 168648, 'artworks-xwX9mxqnpHCYAnHz-Ac2lzQ-large.png'),
      track('OsamaSon', 'cts-v', 'osamason/cts-v-prod-thrty', '1487673061', 120059, 'artworks-4TVLPiksEYIdLXgm-7zVpmQ-large.jpg'),
      track('2slimey', 'I serve bass', '2slimey4eva/i-serve-bass', '2211092291', 95922, 'artworks-S1yF7czoMmT2wpYz-h45kyg-large.jpg'),
      track('Ken Carson', 'Fighting My Demons', 'kencarson/fighting-demons', '1638569946', 150439, 'artworks-x0onRvFCoE2qIirN-7iv7vA-large.jpg'),
      track('che', 'Og Ginobili', 'che/og-ginobili-4', '2342295023', 119172, 'artworks-xwX9mxqnpHCYAnHz-Ac2lzQ-large.png'),
      track('OsamaSon', 'just score it', 'osamason/just-score-it-prod-gyro-lil-o', '1812176694', 105300, 'artworks-NPVHmCCnnIRn5LtC-gTlnUA-large.jpg'),
      track('2slimey', 'MakkUp', '2slimey4eva/makkup-prod-ok', '1968016819', 98011, 'artworks-Pnzy7UBCx0KzzoY6-qXpKnw-large.jpg'),
      track('Ken Carson', 'Lose It', 'kencarson/lose-it', '1638569916', 140852, 'artworks-x0onRvFCoE2qIirN-7iv7vA-large.jpg'),
      track('Destroy Lonely', 'NOSTYLIST', 'destroylonely/nostylist', '1321781938', 180036, 'artworks-NwzZ9ZinotLsUjdQ-QDh3SQ-large.jpg'),
      track('Ken Carson', "Jennifer's Body", 'kencarson/jennifers-body', '1638570144', 158563, 'artworks-x0onRvFCoE2qIirN-7iv7vA-large.jpg'),
      track('OsamaSon', 'withdrawals (feat. Nettspend)', 'osamason/withdrawals-feat-nettspend', '1857314361', 137169, 'artworks-4ykyn0RLCwPNOBN1-tMoyNw-large.jpg'),
      track('che', 'DMX', 'che/dmx-3', '2342295029', 155034, 'artworks-xwX9mxqnpHCYAnHz-Ac2lzQ-large.png'),
      track('2slimey', 'Roc', '2slimey4eva/roc', '2211092732', 107076, 'artworks-S1yF7czoMmT2wpYz-h45kyg-large.jpg'),
      track('Yeat', 'Gët Busy', 'lilyeat/get-busy-prod-flansie-skimayne', '1115323483', 157806, 'artworks-Zb0xzFyB6O9TdNFO-Wg82Jw-large.jpg'),
    ],
  },
];

export const libraryMixes: Mix[] = [
  {
    title: 'некий подшар', genre: 'Drain', cover: 'Aurora',
    tracks: [
      track('Bladee', 'Reality Surf', 'bladee1000/reality-surf', '854420344', 123638, 'artworks-twZQezAhegwp-0-large.png'),
      track('Yung Lean', 'AF1s (feat. Ecco2k)', 'yung-lean-doer/af1s-ft-ecco2k', '248677841', 220832, 'artworks-000148441444-7ja3l5-large.jpg'),
      track('Thaiboy Digital', 'Western Union', 'thaiboy-digital/western-union', '1265097961', 120033, 'artworks-Lj9UTDIy42ag-0-large.png'),
      track('Bladee', 'WASTER', 'bladee1000/12-waster', '551284074', 121768, 'artworks-000464626440-7yroqx-large.jpg'),
      track('Ecco2k', 'AAA Powerline', 'gravityboys/powerline', '393507756', 252079, 'artworks-000296425272-oarb0o-large.jpg'),
      track('Yung Lean', 'Ginseng Strip 2002', 'yung-lean-doer/ginseng-strip-2002', '75574896', 154110, 'artworks-000038664288-q4rrc6-large.jpg'),
    ],
  },
  {
    title: 'чото нашептал в микро от вебки и ничо вродь', genre: 'slung / plugg', cover: 'Petals',
    lineup: ['lungskull', 'jaydes', 'yuke', '*67', 'akoge', 'pinkblxxd'],
    tracks: [
      track('yuke', 'won (feat. jaydes, lungskull & *67)', 'yuke/won', '1025621947', 99318, 'artworks-FJkBqtMRyyb5L4qr-nxCBzA-large.jpg'),
      track('lungskull', 'on sight (feat. jaydes)', 'lungskull/on-sight-w-evvls', '1067064121', 120085, 'artworks-2sQ5zqcdBfpf5ETZ-ZA2QIA-large.jpg'),
      track('lungskull', 'stuck (feat. yuke)', 'lungskull/stuck-w-yuke-astral', '1118220550', 109505, 'artworks-yxw2XhcVrT8c3Zc3-zEJ1fA-large.jpg'),
      track('yuke', 'my bad (feat. jaydes)', 'yuke/my-bad', '1861018530', 125440, 'artworks-d9JyU7Ca6X5HQb4H-Jvouug-large.jpg'),
      track('akoge', 'green (feat. lungskull)', 'akoge/lungskull-x-akoge-green', '1617435012', 129097, 'artworks-D6yAqkj7gCvT8akD-YPel4Q-large.jpg'),
      track('yuke', 'ick (feat. jaydes)', 'yuke/ick-ft-jaydes', '2362511258', 164838, 'artworks-N1v83VlIYJhXVvYo-PY7GQA-large.jpg'),
      track('lungskull', 'Drake Bel (feat. yuke)', 'lungskull/drake-bel-w-yuke', '1778798694', 110916, 'artworks-Y9apIEeVG01T71aI-5RYDtw-large.jpg'),
      track('yuke', 'hi tech (feat. jaydes)', 'yuke/hi-tech', '1247986816', 99396, 'artworks-sfywQaKvEomb5RzA-gd0Ilw-large.jpg'),
      track('pinkblxxd', 'demon (feat. lungskull)', 'pinkblxxd/jackynblxxd', '1233146458', 126981, 'artworks-N4db71TMDD3PIPdo-QW3gjQ-large.jpg'),
      track('yuke', 'MEDUSA (feat. jaydes)', 'yuke/medusa', '1457480743', 128967, 'artworks-ePSwzZzQk3ddz7BM-BqQyPw-large.jpg'),
      track('lungskull', 'coast', 'lungskull/coast', '1018046266', 109479, 'artworks-PZYZE7jXOdmKPqwQ-jaQTJQ-large.jpg'),
      track('yuke', 'too much (feat. jaydes)', 'yuke/2much', '1689832848', 122723, 'artworks-V6Jmafz7eF7CzZ7K-R4TR7g-large.jpg'),
      track('lungskull', 'cant get enough', 'lungskull/cant-get-enough', '1471756783', 109035, 'artworks-7Xctz9EpgmmEVglS-NxkYyg-large.jpg'),
      track('yuke', 'jaydes — howl (prod. yuke)', 'yuke/howl', '1272277666', 74867, 'artworks-7RgoqfiW5p9RMEdB-EVJvsg-large.jpg'),
    ],
  },
];

export const allMixes = [...moods, ...libraryMixes];
