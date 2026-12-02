# sites_host::dim_placeholder

Small SGR parser tracking DIM per visible suffix character. Resets 0/22 clear DIM, 2 sets it; extended38/48/58 color palette/RGB arguments are skipped as values, not interpreted as attributes. This prevents RGB channel2 or a DIM arrow prefix from making a typed white draft look like an empty placeholder. Unit tests cover genuine DIM placeholders, resets, truecolor values and typed drafts beginning with placeholder words.
