use pebble_quick::speech::speech_language;

#[test]
fn the_language_a_message_is_read_in_its_script_and_for_latin_letters_its_little_words() {
    assert_eq!(speech_language("Good morning! How are you today?"), "en");
    assert_eq!(speech_language("صباح الخير، كيف حالك اليوم؟"), "ar");
    assert_eq!(speech_language("Bonjour, je suis très content de vous voir."), "fr");
    assert_eq!(speech_language("Hola, ¿qué tal? Es un buen día para la playa."), "es");
    assert_eq!(speech_language("Ich bin heute nicht zu Hause, und du?"), "de");
    assert_eq!(speech_language("Привет, как дела?"), "ru");
    assert_eq!(speech_language("你好，今天怎么样？"), "zh");
    assert_eq!(speech_language("こんにちは、元気ですか"), "ja");
    assert_eq!(speech_language("سلام، چطوری؟"), "fa");
    assert_eq!(speech_language("The function `x` failed. سبب الخطأ هو أن المتغير غير معرّف في هذا السطر"), "ar"); // mostly Arabic
    assert_eq!(speech_language("12345"), "en");
}
