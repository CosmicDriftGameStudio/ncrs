//! The text of a mail written by the local model: one context for this one
//! task, the reply held to the `{"text": ...}` grammar.

use std::num::NonZeroU32;

use llama_cpp_2::llama_batch::LlamaBatch;

use super::{chat_threads, LocalModel, MAX_BATCH_TOKENS};
use crate::chat::{draft_grammar, draft_user_message, DraftRequest, DRAFT_SYSTEM_PROMPT};
use crate::error::AiError;

/// Room for the instructions, the facts, the replied mail and the text.
const DRAFT_CONTEXT_TOKENS: usize = 4096;
/// A mail text of a few paragraphs.
const MAX_DRAFT_TOKENS: usize = 700;
const MAIL_TAIL: &str = "<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n";

impl LocalModel {
    pub(in crate::local) fn write_draft(&self, request: &DraftRequest) -> Result<String, AiError> {
        let vocab = self.model.vocab();
        let head =
            format!("<|im_start|>system\n{DRAFT_SYSTEM_PROMPT}<|im_end|>\n<|im_start|>user\n");
        let mut tokens = vocab.tokenize(head.as_bytes(), vocab.should_add_bos(), true);
        let tail = vocab.tokenize(MAIL_TAIL.as_bytes(), false, true);

        let train_limit = usize::try_from(self.model.n_ctx_train()).unwrap_or(usize::MAX);
        let context_tokens = DRAFT_CONTEXT_TOKENS.min(train_limit);
        let too_small = AiError::Model("the context is too small for the instructions");
        let room = context_tokens
            .checked_sub(tokens.len() + tail.len() + MAX_DRAFT_TOKENS)
            .ok_or_else(|| too_small.clone())?;
        // The message is the user's and the sender's text: special tokens in
        // it stay plain text and cannot end the turn.
        let message = vocab.tokenize(draft_user_message(request).as_bytes(), false, false);
        if message.len() > room {
            return Err(AiError::TooLong);
        }
        tokens.extend(message);
        tokens.extend(tail);

        let n_ctx = u32::try_from(context_tokens)
            .ok()
            .and_then(NonZeroU32::new)
            .ok_or(too_small)?;
        let batch_tokens = n_ctx.get().min(MAX_BATCH_TOKENS);
        let batch_len = usize::try_from(batch_tokens).unwrap_or(1);
        let mut context = self.new_context(n_ctx, batch_tokens, chat_threads())?;
        let mut batch = LlamaBatch::new(batch_len, 1);
        self.decode_tokens(&mut context, &mut batch, &tokens, 0, batch_len)?;
        let raw = self.sample_reply(
            &mut context,
            &mut batch,
            &draft_grammar(),
            tokens.len(),
            MAX_DRAFT_TOKENS,
        )?;
        crate::chat::parse_draft(&raw)
    }
}
