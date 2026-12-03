package com.pos.newUI.terminal

import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.annotation.RequiresApi
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.pos.core.PayStatus
import com.pos.newUI.AppState

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.getValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate

import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import com.pos.R
import com.pos.common

import com.pos.newUI.Screen

@RequiresApi(Build.VERSION_CODES.P)
@Composable
fun StatusScreen() {
    AppState.setAppTitle("Terminal")
    BackHandler {
        //do nothing
    }
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center
    ) {
        // Карточка со статусом операции
        Card(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp),
            shape = RoundedCornerShape(16.dp),
            elevation = CardDefaults.cardElevation(12.dp)
        ) {
            Column(
                modifier = Modifier
                    .padding(24.dp),
                horizontalAlignment = Alignment.CenterHorizontally
            ) {

                Text(
                    text = "AMOUNT: %s %s".format(AppState.amount.value, AppState.currency.value),
                    fontSize = 15.sp,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.padding(bottom = 10.dp)
                )


                // Картинка статуса
                Card(
                    shape = RoundedCornerShape(100.dp),
                    modifier = Modifier
                        .size(220.dp)
                        .padding(8.dp),
                    elevation = CardDefaults.cardElevation(8.dp)
                ) {
                    if (AppState.currentStatus.value == PayStatus.PROCESSING) {
                        RotatingCircleAnimation() // Добавляем анимацию
                    } else {
                        Icon(
                            painter = painterResource(
                                id = when (AppState.currentStatus.value) {
                                    PayStatus.WAIT_FOR_CARD -> R.drawable.wait_card
                                    PayStatus.SUCCESS -> R.drawable.check
                                    PayStatus.ERROR -> R.drawable.error
                                    else -> R.drawable.error
                                }
                            ),
                            contentDescription = "Status Icon",
                            modifier = Modifier.fillMaxSize(),
                            tint = Color.Unspecified
                        )
                    }
                }

                Spacer(modifier = Modifier.height(24.dp))

                // Текст статуса
                Text(
                    text = AppState.currentStatusText.value,
                    fontSize = 20.sp,
                    fontWeight = FontWeight.Medium,
                    modifier = Modifier.padding(vertical = 8.dp)
                )

                Spacer(modifier = Modifier.height(16.dp))

                // Контейнер для кнопки с фиксированной высотой
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(60.dp),
                    contentAlignment = Alignment.Center
                ) {
                    if (AppState.currentStatus.value != PayStatus.PROCESSING) {
                        Button(
                            onClick = {
                                btnContinue()
                            },
                            modifier = Modifier
                                .fillMaxWidth(),
                            shape = RoundedCornerShape(12.dp),
                            colors = ButtonDefaults.buttonColors(
                                containerColor = Color(0xFF007AFF),
                                contentColor = Color.White
                            ),
                            elevation = ButtonDefaults.buttonElevation(8.dp)
                        ) {
                            Text(
                                text = if (AppState.currentStatus.value == PayStatus.WAIT_FOR_CARD) "CANCEL" else "CONTINUE",
                                fontSize = 18.sp
                            )
                        }
                    }
                }
            }
        }
    }
}


@Composable
fun RotatingCircleAnimation() {
    // Параметры анимации
    val infiniteTransition = rememberInfiniteTransition()
    val rotation by infiniteTransition.animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1500, easing = LinearEasing),
            repeatMode = RepeatMode.Restart
        )
    )

    // Вращающийся индикатор
    Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier
            .size(220.dp)
    ) {
        Canvas(modifier = Modifier.size(160.dp)) {
            rotate(rotation) {
                // Внешний круг (тонкая линия)
                drawCircle(
                    color = Color(0xFF007AFF),
                    radius = size.minDimension / 2.5f,
                    style = Stroke(width = 8.dp.toPx()) // Толщина внешнего круга
                )

                // Внутренний "разрыв" для эффекта вращения
                drawArc(
                    color = Color(0xFF007AFF),
                    startAngle = 0f,
                    sweepAngle = 90f, // Угол дуги
                    useCenter = false,
                    style = Stroke(width = 8.dp.toPx())
                )
            }
        }
    }
}

fun btnContinue(){
    try {
        common!!.core.stopTrans()
        AppState.setActiveScreen(Screen.Sale)
    }catch (e: Exception){

    }
}