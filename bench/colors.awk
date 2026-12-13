# Pior caso de pintura: tela cheia, cor de fundo e de texto diferentes em
# cada célula, `frames` telas distintas em sequência (cada uma repinta todas
# as linhas). Uso: awk -f colors.awk -v cols=300 -v rows=80 -v frames=20
BEGIN {
  srand(1)
  chars = "abcdefghijklmnopqrstuvwxyz0123456789"
  for (f = 0; f < frames; f++) {
    printf "\033[H"
    for (r = 0; r < rows; r++) {
      for (c = 0; c < cols; c++) {
        printf "\033[38;2;%d;%d;%dm\033[48;2;%d;%d;%dm%s",
          int(rand() * 256), int(rand() * 256), int(rand() * 256),
          int(rand() * 256), int(rand() * 256), int(rand() * 256),
          substr(chars, int(rand() * 36) + 1, 1)
      }
      if (r < rows - 1) printf "\r\n"
    }
  }
  printf "\033[0m"
}
