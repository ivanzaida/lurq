/// How a video's frames come to the screen, as what draws them found when it opened them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardFramesWay {
  /// Drawn from where the decoder put them: nothing is copied.
  Card,
  /// The card that draws does not open the surfaces, and another does: the decoder is on another card. Each
  /// frame is copied through memory to the card that draws. On Windows alone.
  Memory,
  /// No card opens the surfaces, or they are not what they are said to be: nothing is drawn.
  Nowhere,
}
