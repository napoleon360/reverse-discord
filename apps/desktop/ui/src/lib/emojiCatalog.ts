export type StandardEmoji = { char: string; names: readonly string[] };

export type EmojiCategory = { id: string; label: string; emojis: readonly StandardEmoji[] };

function list(entries: string): StandardEmoji[] {
  return entries
    .trim()
    .split(/\s+/)
    .map((entry) => {
      const [char, ...names] = entry.split("|");
      return { char, names };
    });
}

export const EMOJI_CATEGORIES: readonly EmojiCategory[] = [
  {
    id: "people",
    label: "Visages",
    emojis: list(`
      😀|grinning 😃|smiley 😄|smile 😁|grin 😆|laughing 😅|sweat_smile 🤣|rofl 😂|joy
      🙂|slight_smile 🙃|upside_down 😉|wink 😊|blush 😇|innocent 🥰|smiling_hearts
      😍|heart_eyes 🤩|star_struck 😘|kissing_heart 😋|yum 😛|stuck_out_tongue
      😜|stuck_out_tongue_winking_eye 🤪|zany 🤑|money_mouth 🤗|hugging 🤭|hand_over_mouth
      🤫|shushing 🤔|thinking 🤐|zipper_mouth 🤨|raised_eyebrow 😐|neutral_face
      😑|expressionless 😶|no_mouth 😏|smirk 😒|unamused 🙄|rolling_eyes 😬|grimacing
      😌|relieved 😔|pensive 😪|sleepy 🤤|drooling 😴|sleeping 😷|mask 🤒|thermometer_face
      🤕|head_bandage 🤢|nauseated 🤮|vomiting 🥵|hot_face 🥶|cold_face 🥴|woozy
      😵|dizzy_face 🤯|exploding_head 🤠|cowboy 🥳|partying_face 😎|sunglasses 🤓|nerd
      🧐|monocle 😕|confused 😟|worried 🙁|slight_frown 😮|open_mouth 😯|hushed
      😲|astonished 😳|flushed 🥺|pleading 😦|frowning 😧|anguished 😨|fearful
      😰|cold_sweat 😥|disappointed_relieved 😢|cry 😭|sob 😱|scream 😖|confounded
      😣|persevere 😞|disappointed 😓|sweat 😩|weary 😫|tired_face 🥱|yawning
      😤|triumph 😡|rage 😠|angry 🤬|cursing 😈|smiling_imp 👿|imp 💀|skull
      💩|poop 🤡|clown 👻|ghost 👽|alien 🤖|robot 😺|smiley_cat 😹|joy_cat 😻|heart_eyes_cat
    `),
  },
  {
    id: "gestures",
    label: "Gestes",
    emojis: list(`
      👋|wave 🤚|raised_back_of_hand ✋|raised_hand 🖖|vulcan 👌|ok_hand 🤌|pinched_fingers
      ✌️|v 🤞|crossed_fingers 🤟|love_you 🤘|metal 🤙|call_me 👈|point_left 👉|point_right
      👆|point_up_2 👇|point_down ☝️|point_up 👍|thumbsup|+1 👎|thumbsdown|-1 ✊|fist
      👊|punch 🤛|left_facing_fist 🤜|right_facing_fist 👏|clap 🙌|raised_hands
      👐|open_hands 🤲|palms_up 🤝|handshake 🙏|pray ✍️|writing_hand 💅|nail_care
      💪|muscle 🦾|mechanical_arm 👀|eyes 🧠|brain 🫶|heart_hands
    `),
  },
  {
    id: "hearts",
    label: "Cœurs et symboles",
    emojis: list(`
      ❤️|heart 🧡|orange_heart 💛|yellow_heart 💚|green_heart 💙|blue_heart 💜|purple_heart
      🖤|black_heart 🤍|white_heart 🤎|brown_heart 💔|broken_heart ❣️|heart_exclamation
      💕|two_hearts 💞|revolving_hearts 💓|heartbeat 💗|heartpulse 💖|sparkling_heart
      💘|cupid 💝|gift_heart 💯|100 💢|anger 💥|boom 💫|dizzy 💦|sweat_drops 💨|dash
      💬|speech_balloon 💭|thought_balloon 💤|zzz ✅|white_check_mark ❌|x ❓|question
      ❗|exclamation ⚠️|warning 🚫|no_entry_sign 🔥|fire ✨|sparkles ⭐|star 🌟|star2
      ⚡|zap 🎵|musical_note 🎶|notes ♻️|recycle 🔔|bell 🔕|no_bell 🆗|ok 🆕|new 🆒|cool
    `),
  },
  {
    id: "nature",
    label: "Animaux et nature",
    emojis: list(`
      🐶|dog 🐱|cat 🐭|mouse 🐹|hamster 🐰|rabbit 🦊|fox 🐻|bear 🐼|panda_face 🐨|koala
      🐯|tiger 🦁|lion 🐮|cow 🐷|pig 🐸|frog 🐵|monkey_face 🙈|see_no_evil 🙉|hear_no_evil
      🙊|speak_no_evil 🐔|chicken 🐧|penguin 🐦|bird 🦆|duck 🦉|owl 🦄|unicorn 🐝|bee
      🦋|butterfly 🐌|snail 🐢|turtle 🐍|snake 🐙|octopus 🦀|crab 🐠|tropical_fish
      🐬|dolphin 🐳|whale 🦈|shark 🐉|dragon 🌵|cactus 🌲|evergreen_tree 🌳|deciduous_tree
      🌴|palm_tree 🌱|seedling 🍀|four_leaf_clover 🍁|maple_leaf 🍄|mushroom 🌷|tulip
      🌹|rose 🌻|sunflower 🌸|cherry_blossom 🌈|rainbow ☀️|sunny 🌙|crescent_moon
      ☁️|cloud ❄️|snowflake 🌊|ocean 🌍|earth_africa
    `),
  },
  {
    id: "food",
    label: "Nourriture",
    emojis: list(`
      🍏|green_apple 🍎|apple 🍐|pear 🍊|tangerine 🍋|lemon 🍌|banana 🍉|watermelon
      🍇|grapes 🍓|strawberry 🍒|cherries 🍑|peach 🥭|mango 🍍|pineapple 🥥|coconut
      🥝|kiwi 🍅|tomato 🥑|avocado 🥕|carrot 🌽|corn 🌶️|hot_pepper 🥐|croissant
      🥖|baguette 🧀|cheese 🥚|egg 🥓|bacon 🍔|hamburger 🍟|fries 🍕|pizza 🌭|hotdog
      🌮|taco 🌯|burrito 🍣|sushi 🍜|ramen 🍝|spaghetti 🍩|doughnut 🍪|cookie 🎂|birthday
      🍰|cake 🍫|chocolate_bar 🍿|popcorn ☕|coffee 🍵|tea 🍺|beer 🍻|beers 🍷|wine_glass
      🥂|champagne_glass 🍸|cocktail 🧃|juice
    `),
  },
  {
    id: "activities",
    label: "Activités et objets",
    emojis: list(`
      ⚽|soccer 🏀|basketball 🏈|football ⚾|baseball 🎾|tennis 🏐|volleyball 🎱|8ball
      🏓|ping_pong 🎮|video_game 🕹️|joystick 🎲|game_die 🧩|jigsaw ♟️|chess_pawn
      🎯|dart 🎳|bowling 🏆|trophy 🥇|first_place 🥈|second_place 🥉|third_place
      🎉|tada 🎊|confetti_ball 🎈|balloon 🎁|gift 🎄|christmas_tree 🎃|jack_o_lantern
      🎤|microphone 🎧|headphones 🎸|guitar 🎹|musical_keyboard 🥁|drum 🎺|trumpet
      🎬|clapper 📷|camera 💻|computer ⌨️|keyboard 🖱️|mouse_three_button 📱|iphone
      💡|bulb 🔋|battery 📚|books ✏️|pencil2 📌|pushpin 📎|paperclip 🔒|lock 🔑|key
      🔨|hammer 🛠️|tools ⚙️|gear 🧪|test_tube 🚀|rocket ✈️|airplane 🚗|red_car 🚲|bike
      ⏰|alarm_clock ⌛|hourglass 💰|moneybag 💎|gem 📦|package 🗑️|wastebasket
    `),
  },
  {
    id: "flags",
    label: "Drapeaux",
    emojis: list(`
      🏁|checkered_flag 🚩|triangular_flag_on_post 🏳️|white_flag 🏴|black_flag
      🏳️‍🌈|rainbow_flag 🇫🇷|flag_fr 🇧🇪|flag_be 🇨🇭|flag_ch 🇨🇦|flag_ca 🇪🇺|flag_eu
      🇬🇧|flag_gb 🇺🇸|flag_us 🇩🇪|flag_de 🇪🇸|flag_es 🇮🇹|flag_it 🇵🇹|flag_pt 🇯🇵|flag_jp
    `),
  },
];

const INDEX: ReadonlyMap<string, string> = new Map(
  EMOJI_CATEGORIES.flatMap((category) =>
    category.emojis.flatMap((emoji) => emoji.names.map((name): [string, string] => [name, emoji.char])),
  ),
);

export function standardEmoji(name: string): string | null {
  return INDEX.get(name) ?? null;
}

export function searchStandard(query: string, limit: number): StandardEmoji[] {
  const needle = query.toLowerCase();
  const found: Array<{ rank: number; emoji: StandardEmoji }> = [];
  for (const category of EMOJI_CATEGORIES) {
    for (const emoji of category.emojis) {
      const rank = Math.min(
        ...emoji.names.map((name) =>
          name.startsWith(needle) ? 0 : name.includes(needle) ? 1 : Number.POSITIVE_INFINITY,
        ),
      );
      if (Number.isFinite(rank)) {
        found.push({ rank, emoji });
      }
    }
  }
  return found
    .sort((left, right) => left.rank - right.rank)
    .slice(0, limit)
    .map((entry) => entry.emoji);
}
